import { RouterProvider } from "react-router-dom";

import { router } from "./app/router";
import { AppProviders } from "./app/providers";

/** 应用根：只负责 provider 与路由，不放业务。 */
export function App() {
  return (
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>
  );
}
