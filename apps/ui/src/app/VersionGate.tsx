import { useEffect, useState } from "react";

import { toAppError } from "../lib/errors";
import { commands, CONTRACT_VERSION } from "../lib/tauri-api";
import type { AppError } from "../lib/tauri-api";

type GateState =
  | { status: "checking" }
  | { status: "ready" }
  | { status: "mismatch"; actual: string; expected: string }
  | { status: "failed"; error: AppError };

/**
 * 启动版本闸门（`interface-contracts.md` §8.2）：
 * 比对 `app_info.contract_version` 与生成 client 的 `CONTRACT_VERSION`，不一致即阻断并提示重装。
 */
export function VersionGate({ children }: { children: React.ReactNode }) {
  const [state, setState] = useState<GateState>({ status: "checking" });

  useEffect(() => {
    let cancelled = false;
    async function check() {
      try {
        const info = await commands.app_info();
        if (cancelled) {
          return;
        }
        setState(
          info.contract_version === CONTRACT_VERSION
            ? { status: "ready" }
            : { status: "mismatch", actual: info.contract_version, expected: CONTRACT_VERSION },
        );
      } catch (error) {
        if (!cancelled) {
          setState({ status: "failed", error: toAppError(error) });
        }
      }
    }
    void check();
    return () => {
      cancelled = true;
    };
  }, []);

  if (state.status === "ready") {
    return <>{children}</>;
  }

  return (
    <div className="version-gate">
      {state.status === "checking" ? (
        <p className="version-gate__text">正在校验契约版本…</p>
      ) : state.status === "mismatch" ? (
        <>
          <h1>版本不匹配</h1>
          <p className="version-gate__text">
            前端契约版本 {state.expected} 与后端 {state.actual} 不一致，请重新安装应用。
          </p>
        </>
      ) : (
        <>
          <h1>启动失败</h1>
          <p className="version-gate__text">
            [{state.error.code}] {state.error.message}
          </p>
        </>
      )}
    </div>
  );
}
