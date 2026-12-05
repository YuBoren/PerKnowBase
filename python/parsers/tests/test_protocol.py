"""协议层单测：帧编解码、信封校验、错误码映射（契约 §6.1/§6.3）。"""

from __future__ import annotations

import json
import unittest
from unittest import mock

from perknow_parsers import protocol


def request_frame(**overrides):
    frame = {"jsonrpc": "2.0", "id": "id-1", "method": "health", "params": {}}
    frame.update(overrides)
    return frame


class EncodeDecodeTest(unittest.TestCase):
    def test_roundtrip_keeps_non_ascii_and_single_line(self):
        frame = request_frame(params={"note": "中文与 emoji ✅"})
        line = protocol.encode_frame(frame)
        self.assertTrue(line.endswith(b"\n"))
        self.assertEqual(line.count(b"\n"), 1)
        self.assertEqual(protocol.decode_frame(line), frame)
        self.assertIn("中文".encode("utf-8"), line)

    def test_encode_is_compact(self):
        line = protocol.encode_frame(request_frame()).decode("utf-8")
        self.assertNotIn(" ", line)

    def test_decode_tolerates_missing_trailing_newline(self):
        line = protocol.encode_frame(request_frame()).rstrip(b"\n")
        self.assertEqual(protocol.decode_frame(line)["method"], "health")

    def test_oversized_frame_rejected(self):
        with mock.patch.object(protocol, "MAX_FRAME_BYTES", 16):
            with self.assertRaises(protocol.ProtocolError) as ctx:
                protocol.decode_frame(b'{"jsonrpc":"2.0","id":"a","method":"health","params":{}}')
        self.assertEqual(ctx.exception.code, int(protocol.JsonRpcCode.INVALID_REQUEST))
        self.assertEqual(ctx.exception.data["reason"], "frame_too_large")

    def test_encode_rejects_oversized_response(self):
        with mock.patch.object(protocol, "MAX_FRAME_BYTES", 16):
            with self.assertRaises(protocol.ProtocolError):
                protocol.encode_frame(request_frame())


class EnvelopeValidationTest(unittest.TestCase):
    def assertCode(self, raw, code):
        with self.assertRaises(protocol.ProtocolError) as ctx:
            protocol.decode_frame(raw)
        self.assertEqual(ctx.exception.code, int(code), msg=ctx.exception.message)

    def test_empty_frame(self):
        self.assertCode(b"   \n", protocol.JsonRpcCode.PARSE_ERROR)

    def test_invalid_json(self):
        self.assertCode(b"{oops}", protocol.JsonRpcCode.PARSE_ERROR)

    def test_non_object(self):
        self.assertCode(b"[1,2,3]", protocol.JsonRpcCode.INVALID_REQUEST)

    def test_wrong_jsonrpc_version(self):
        raw = json.dumps(request_frame(jsonrpc="1.0")).encode("utf-8")
        self.assertCode(raw, protocol.JsonRpcCode.INVALID_REQUEST)

    def test_missing_id(self):
        frame = request_frame()
        del frame["id"]
        self.assertCode(json.dumps(frame).encode("utf-8"), protocol.JsonRpcCode.INVALID_REQUEST)

    def test_empty_method(self):
        self.assertCode(json.dumps(request_frame(method="")).encode("utf-8"), protocol.JsonRpcCode.INVALID_REQUEST)

    def test_params_must_be_object(self):
        self.assertCode(json.dumps(request_frame(params=[1])).encode("utf-8"), protocol.JsonRpcCode.INVALID_PARAMS)

    def test_frame_kind_rejects_mixed_members(self):
        frame = request_frame()
        frame["result"] = {"ok": True}
        with self.assertRaises(protocol.ProtocolError):
            protocol.frame_kind(frame)

    def test_frame_kind_detects_success_and_failure(self):
        self.assertEqual(protocol.frame_kind({"jsonrpc": "2.0", "id": "a", "result": {}}), "success")
        self.assertEqual(
            protocol.frame_kind({"jsonrpc": "2.0", "id": "a", "error": {"code": -32099, "message": "x"}}),
            "failure",
        )


class ErrorMappingTest(unittest.TestCase):
    def test_contract_mapping_is_complete(self):
        expected = {
            -32001: "PARSER_UNAVAILABLE",
            -32002: "CANCELLED",
            -32010: "PARSE_FAILED",
            -32011: "PARSE_UNSUPPORTED",
            -32012: "PATH_NOT_FOUND",
            -32099: "INTERNAL",
        }
        for code, app_code in expected.items():
            self.assertEqual(protocol.app_code_for(code), app_code)

    def test_unknown_code_falls_back_to_internal(self):
        self.assertEqual(protocol.app_code_for(-32601), "INTERNAL")
        self.assertEqual(protocol.app_code_for(-99999), "INTERNAL")

    def test_retryable_flags(self):
        self.assertTrue(protocol.retryable_for("PARSER_UNAVAILABLE"))
        self.assertFalse(protocol.retryable_for("PARSE_UNSUPPORTED"))
        self.assertFalse(protocol.retryable_for("INTERNAL"))

    def test_error_frame_shape(self):
        error = protocol.ProtocolError(protocol.JsonRpcCode.PARSE_FAILED, "parse failed", {"file_id": "f1"})
        frame = protocol.error_frame("req-1", error)
        self.assertEqual(frame["jsonrpc"], "2.0")
        self.assertEqual(frame["id"], "req-1")
        self.assertEqual(frame["error"]["code"], -32010)
        self.assertEqual(frame["error"]["data"]["app_code"], "PARSE_FAILED")
        self.assertIs(frame["error"]["data"]["retryable"], True)
        self.assertEqual(frame["error"]["data"]["file_id"], "f1")

    def test_error_frame_allows_retryable_override(self):
        error = protocol.ProtocolError(
            protocol.JsonRpcCode.PROTOCOL_MISMATCH,
            "mismatch",
            {"retryable": False, "reason": "protocol_major_mismatch"},
        )
        data = protocol.error_frame("req-1", error)["error"]["data"]
        self.assertEqual(data["app_code"], "PARSER_UNAVAILABLE")
        self.assertIs(data["retryable"], False)
