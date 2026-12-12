/**
 * 生成契约要求的 UUIDv7（RFC 9562，小写带连字符、按时间可排序）。
 * 用于前端生成的 `request_id`（`contracts/data-model.md` §2.7）。
 */

function byteToHex(byte: number): string {
  return byte.toString(16).padStart(2, "0");
}

/** 48 位 Unix 毫秒时间戳 + 74 位随机数（版本 7、变体 10）。 */
export function uuidv7(now: number = Date.now()): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);

  const ms = BigInt(now) & 0xff_ff_ff_ff_ff_ffn;
  bytes[0] = Number((ms >> 40n) & 0xffn);
  bytes[1] = Number((ms >> 32n) & 0xffn);
  bytes[2] = Number((ms >> 24n) & 0xffn);
  bytes[3] = Number((ms >> 16n) & 0xffn);
  bytes[4] = Number((ms >> 8n) & 0xffn);
  bytes[5] = Number(ms & 0xffn);

  // 版本 7（第 7 字节高 4 位 = 0111）。
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  // 变体 10（第 9 字节高 2 位 = 10）。
  bytes[8] = (bytes[8] & 0x3f) | 0x80;

  const hex = Array.from(bytes, byteToHex).join("");
  return (
    `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-` +
    `${hex.slice(16, 20)}-${hex.slice(20)}`
  );
}
