export interface DecodedHex {
  text: string | null;
  byteLength: number;
  isUtf8: boolean;
}

export function hexToBytes(hex: string): Uint8Array {
  if (!hex) return new Uint8Array(0);
  if (hex.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(hex)) {
    throw new TypeError("Invalid hexadecimal byte string");
  }
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return bytes;
}

export function bytesToHex(bytes: Uint8Array): string {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

export function utf8ToHex(text: string): string {
  return bytesToHex(new TextEncoder().encode(text));
}

function hasDisallowedControlChars(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if ((code <= 0x08) || code === 0x0b || code === 0x0c || (code >= 0x0e && code <= 0x1f)) {
      return true;
    }
  }
  return false;
}

export function decodeHexSafe(hex: string): DecodedHex {
  try {
    const bytes = hexToBytes(hex);
    const decoder = new TextDecoder("utf-8", { fatal: true });
    const text = decoder.decode(bytes);
    const hasControl = hasDisallowedControlChars(text);
    return {
      text: hasControl ? null : text,
      byteLength: bytes.byteLength,
      isUtf8: !hasControl,
    };
  } catch {
    return {
      text: null,
      byteLength: Math.floor(hex.length / 2),
      isUtf8: false,
    };
  }
}
