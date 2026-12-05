"""黄金报文自检：帧形态、错误码覆盖、与 schema/§2.4 一致、可回放。

CI 里装了 jsonschema 才会跑"按 schema 校验"；本地缺库时改用内置结构检查，
并在输出里说明用的是哪一种引擎（不把降级当已通过）。
"""

from __future__ import annotations

import importlib.util
import json
import unittest

from perknow_parsers import models, protocol
from tests import GOLDEN_DIR, REPO_ROOT, SCHEMA_PATH

try:  # 首选：CI 会安装的 jsonschema
    import jsonschema  # type: ignore
except Exception:  # noqa: BLE001 - 缺库时退回仓库内置最小校验器
    jsonschema = None


def load_builtin_validator():
    """复用 scripts/validate-schemas.py 的内置最小校验器（A 维护，避免两套实现漂移）。

    只在本机缺 jsonschema 时使用；脚本签名若变化则跳过深度校验而不是假装通过。
    """
    path = REPO_ROOT / "scripts" / "validate-schemas.py"
    if not path.is_file():
        return None
    spec = importlib.util.spec_from_file_location("perknow_validate_schemas", path)
    if spec is None or spec.loader is None:
        return None
    module = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except Exception:  # noqa: BLE001
        return None
    if not hasattr(module, "validate"):
        return None
    return module


BUILTIN_VALIDATOR = load_builtin_validator()

ENVELOPE_KEYS = {
    "request": {"jsonrpc", "id", "method", "params"},
    "success": {"jsonrpc", "id", "result"},
    "failure": {"jsonrpc", "id", "error"},
}

CONTRACT_ERROR_CODES = {-32001, -32002, -32010, -32011, -32012, -32099}


def golden_paths():
    return sorted(path for path in GOLDEN_DIR.glob("*.json"))


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


class GoldenFrameTest(unittest.TestCase):
    def setUp(self):
        self.paths = golden_paths()

    def test_samples_exist(self):
        self.assertGreaterEqual(len(self.paths), 12, "黄金报文少于 12 个，方法/错误码覆盖不足")

    def test_envelope_is_exact(self):
        for path in self.paths:
            with self.subTest(sample=path.name):
                frame = load(path)
                kind = protocol.frame_kind(frame)
                self.assertEqual(set(frame), ENVELOPE_KEYS[kind])
                self.assertEqual(frame["jsonrpc"], protocol.JSONRPC_VERSION)
                self.assertIsInstance(frame["id"], str)
                self.assertTrue(frame["id"])

    def test_error_frames_carry_contract_app_code(self):
        schema = json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))
        valid_app_codes = set(schema["$defs"]["error_codes"]["enum"])
        for path in self.paths:
            frame = load(path)
            if protocol.frame_kind(frame) != "failure":
                continue
            with self.subTest(sample=path.name):
                error = frame["error"]
                self.assertIn(error["code"], CONTRACT_ERROR_CODES)
                self.assertIsInstance(error["message"], str)
                self.assertIn("app_code", error["data"])
                self.assertIn(error["data"]["app_code"], valid_app_codes)
                self.assertIsInstance(error["data"]["retryable"], bool)

    def test_every_contract_error_code_has_a_sample(self):
        codes = {
            int(load(path)["error"]["code"])
            for path in self.paths
            if protocol.frame_kind(load(path)) == "failure"
        }
        self.assertEqual(codes, CONTRACT_ERROR_CODES)

    def test_method_pairs_are_consistent(self):
        requests = {}
        responses = {}
        for path in self.paths:
            frame = load(path)
            kind = protocol.frame_kind(frame)
            if kind == "request":
                requests[frame["method"]] = frame
            elif kind == "success":
                responses[path.name.removesuffix(".response.json")] = frame
        for method in ("initialize", "health", "parse_file", "cancel", "shutdown"):
            with self.subTest(method=method):
                self.assertIn(method, requests)
                self.assertIn(method, responses)
                self.assertEqual(requests[method]["id"], responses[method]["id"])

    def test_parse_response_matches_parsed_document_contract(self):
        frame = load(GOLDEN_DIR / "parse_file.response.json")
        document = models.ParsedDocument.from_dict(frame["result"])
        self.assertEqual(document.to_dict(), frame["result"])
        self.assertEqual([block.block_type for block in document.blocks], ["TITLE", "TEXT", "CODE"])
        self.assertEqual([block.order for block in document.blocks], [0, 1, 2])

    def test_initialize_and_health_results_match_models(self):
        init = load(GOLDEN_DIR / "initialize.response.json")["result"]
        self.assertEqual(
            set(init),
            {"protocol_version", "mineru_version", "supported_formats", "device"},
        )
        health = load(GOLDEN_DIR / "health.response.json")["result"]
        expected = set(models.HealthResult(
            ok=True,
            protocol_version="1.0",
            mineru_version="x",
            inflight=0,
            supported_formats=(),
            uptime_ms=0,
        ).to_dict())
        self.assertEqual(set(health), expected)

    def test_schema_validation(self):
        schema = json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))
        if jsonschema is not None:
            jsonschema.Draft202012Validator.check_schema(schema)
            validator = jsonschema.Draft202012Validator(schema)
            for path in self.paths:
                with self.subTest(sample=path.name, engine="jsonschema"):
                    found = sorted(validator.iter_errors(load(path)), key=lambda err: list(err.path))
                    self.assertEqual(found, [], msg="; ".join(error.message for error in found))
            return
        if BUILTIN_VALIDATOR is not None:
            for path in self.paths:
                with self.subTest(sample=path.name, engine="builtin"):
                    errors = []
                    BUILTIN_VALIDATOR.validate(load(path), schema, schema, "/" + path.stem, errors)
                    self.assertEqual(errors, [], msg="; ".join(f"{msg} at {where}" for where, msg in errors))
            return
        self.skipTest("既无 jsonschema 也无 scripts/validate-schemas.py：只跑了内置结构检查")
