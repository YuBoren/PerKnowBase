import { describe, expect, it } from "vitest";

import { uuidv7 } from "./uuid";

const UUID_V7 = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

describe("uuidv7", () => {
  it("emits a lowercase hyphenated UUID with version 7 and variant 10", () => {
    expect(uuidv7()).toMatch(UUID_V7);
  });

  it("is unique across calls", () => {
    expect(uuidv7()).not.toBe(uuidv7());
  });

  it("orders by timestamp (sortable)", () => {
    expect(uuidv7(1000) < uuidv7(2000)).toBe(true);
  });
});
