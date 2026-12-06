import { RouterProvider } from "react-router-dom";

import { AppProviders } from "./app/providers";
import { router } from "./app/router";
import { VersionGate } from "./app/VersionGate";

/** 应用根：先过契约版本闸门，再挂 provider 与路由。 */
export function App() {
  return (
    <AppProviders>
      <VersionGate>
        <RouterProvider router={router} />
      </VersionGate>
    </AppProviders>
  );
}
