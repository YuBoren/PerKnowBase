"""server 单测：方法集、初始化守卫、错误码、stdout 纯净度、golden 回放。"""

from __future__ import annotations

import io
import json
import unittest

from perknow_parsers import models, protocol
from perknow_parsers.server import ECHO_MINERU_VERSION, SidecarServer
from tests import GOLDEN_DIR


def load_frame(name):
    return json.loads((GOLDEN_DIR / name).read_text(encoding="utf-8"))


def run(frames, golden_dir=None):
    stdin = io.BytesIO(b"".join(protocol.encode_frame(frame) for frame in frames))
    out = io.BytesIO()
    code = SidecarServer(out=out, golden_dir=golden_dir).serve(stdin)
    raw = out.getvalue()
    responses = [json.loads(line) for line in raw.splitlines() if line.strip()]
    return code, responses, raw


def request(method, params=None, request_id="req-1"):
    return {"jsonrpc": "2.0", "id": request_id, "method": method, "params": params or {}}


class LifecycleTest(unittest.TestCase):
    def test_full_session(self):
        code, responses, raw = run(
            [
                request("initialize", {"protocol_version": "1.0", "max_parallel": 2}),
                request("health"),
                request(
                    "parse_file",
                    {
                        "file_id": "f1",
                        "kb_id": "kb1",
                        "rel_path": "optics/basics.md",
                        "abs_path": "/kb/kb1/files/optics/basics.md",
                        "format": "markdown",
                        "cache_dir": "/kb/kb1/cache/f1/abc",
                        "options": {"mode": "standard", "keep_cache": True, "ocr": False},
                    },
                ),
                request("shutdown"),
            ]
        )
        self.assertEqual(code, 0)
        self.assertEqual(len(responses), 4)
        self.assertEqual(raw.count(b"\n"), 4)
        self.assertEqual(responses[0]["result"]["protocol_version"], protocol.PROTOCOL_VERSION)
        self.assertEqual(responses[0]["result"]["mineru_version"], ECHO_MINERU_VERSION)
        self.assertIn("markdown", responses[0]["result"]["supported_formats"])
        self.assertTrue(responses[0]["result"]["supported_formats"])
        health = responses[1]["result"]
        self.assertTrue(health["ok"])
        self.assertEqual(health["inflight"], 0)
        self.assertIn("uptime_ms", health)
        document = models.ParsedDocument.from_dict(responses[2]["result"])
        self.assertEqual(document.parser.name, "echo")
        self.assertEqual(document.rel_path, "optics/basics.md")
        self.assertEqual([w.code for w in document.warnings], ["FALLBACK"])
        self.assertTrue(responses[3]["result"]["ok"])

    def test_parse_before_initialize_is_rejected(self):
        _, responses, _ = run(
            [
                request(
                    "parse_file",
                    {
                        "file_id": "f1",
                        "kb_id": "kb1",
                        "rel_path": "a.md",
                        "abs_path": "/kb/a.md",
                        "format": "markdown",
                        "cache_dir": "/kb/cache",
                    },
                )
            ]
        )
        error = responses[0]["error"]
        self.assertEqual(error["code"], -32001)
        self.assertEqual(error["data"]["reason"], "not_initialized")
        self.assertTrue(error["data"]["retryable"])

    def test_protocol_major_mismatch(self):
        _, responses, _ = run([request("initialize", {"protocol_version": "2.0"})])
        error = responses[0]["error"]
        self.assertEqual(error["code"], -32001)
        self.assertIs(error["data"]["retryable"], False)
        self.assertEqual(error["data"]["app_code"], "PARSER_UNAVAILABLE")

    def test_minor_mismatch_is_accepted_with_warning(self):
        _, responses, _ = run([request("initialize", {"protocol_version": "1.3"})])
        self.assertEqual(responses[0]["result"]["protocol_version"], protocol.PROTOCOL_VERSION)


class DispatchTest(unittest.TestCase):
    def test_unknown_method(self):
        _, responses, _ = run([request("parse_dir")])
        error = responses[0]["error"]
        self.assertEqual(error["code"], -32601)
        self.assertEqual(error["data"]["reason"], "method_not_found")
        self.assertEqual(error["data"]["method"], "parse_dir")

    def test_invalid_params(self):
        _, responses, _ = run([request("initialize", {"app_version": "0.1.0"})])
        self.assertEqual(responses[0]["error"]["code"], -32602)

    def test_unsupported_format(self):
        _, responses, _ = run(
            [
                request("initialize", {"protocol_version": "1.0"}),
                request(
                    "parse_file",
                    {
                        "file_id": "f1",
                        "kb_id": "kb1",
                        "rel_path": "setup.exe",
                        "abs_path": "/kb/setup.exe",
                        "format": "exe",
                        "cache_dir": "/kb/cache",
                    },
                ),
            ]
        )
        error = responses[1]["error"]
        self.assertEqual(error["code"], -32011)
        self.assertEqual(error["data"]["app_code"], "PARSE_UNSUPPORTED")
        self.assertIs(error["data"]["retryable"], False)

    def test_cancel_unknown_id_is_false(self):
        _, responses, _ = run([request("cancel", {"id": "no-such-request"})])
        self.assertEqual(responses[0]["result"], {"cancelled": False})

    def test_cancel_accepts_target_id_alias(self):
        _, responses, _ = run([request("cancel", {"target_id": "no-such-request"})])
        self.assertEqual(responses[0]["result"], {"cancelled": False})

    def test_cancel_requires_target(self):
        _, responses, _ = run([request("cancel", {})])
        self.assertEqual(responses[0]["error"]["code"], -32602)

    def test_health_available_before_initialize(self):
        _, responses, _ = run([request("health")])
        self.assertEqual(responses[0]["result"]["ok"], True)


class TransportTest(unittest.TestCase):
    def test_blank_lines_are_ignored(self):
        frame = protocol.encode_frame(request("health"))
        stdin = io.BytesIO(b"\n" + frame + b"\n\n" + protocol.encode_frame(request("health", request_id="req-2")))
        out = io.BytesIO()
        code = SidecarServer(out=out).serve(stdin)
        self.assertEqual(code, 0)
        self.assertEqual(len(out.getvalue().splitlines()), 2)

    def test_invalid_json_exits_with_restart_code(self):
        out = io.BytesIO()
        code = SidecarServer(out=out).serve(io.BytesIO(b"{oops}\n"))
        self.assertEqual(code, 2)
        self.assertEqual(out.getvalue(), b"")

    def test_eof_exits_cleanly(self):
        out = io.BytesIO()
        self.assertEqual(SidecarServer(out=out).serve(io.BytesIO(b"")), 0)


class GoldenReplayTest(unittest.TestCase):
    def test_replay_reproduces_golden_frames(self):
        requests = [
            load_frame("initialize.request.json"),
            load_frame("health.request.json"),
            load_frame("parse_file.request.json"),
            load_frame("cancel.request.json"),
            load_frame("shutdown.request.json"),
        ]
        code, responses, _ = run(requests, golden_dir=GOLDEN_DIR)
        self.assertEqual(code, 0)
        expected = [
            load_frame("initialize.response.json"),
            load_frame("health.response.json"),
            load_frame("parse_file.response.json"),
            load_frame("cancel.response.json"),
            load_frame("shutdown.response.json"),
        ]
        self.assertEqual(responses, expected)

    def test_replay_frames_are_byte_identical(self):
        """回放输出必须与样例文件逐字节一致（同一份序列化口径，mock 与契约不漂移）。"""
        names = [
            "initialize.request.json",
            "health.request.json",
            "parse_file.request.json",
            "cancel.request.json",
            "shutdown.request.json",
        ]
        requests = [load_frame(name) for name in names]
        _, _, raw = run(requests, golden_dir=GOLDEN_DIR)
        expected = b"".join(
            (GOLDEN_DIR / name.replace(".request.json", ".response.json")).read_bytes() for name in names
        )
        self.assertEqual(raw, expected)
