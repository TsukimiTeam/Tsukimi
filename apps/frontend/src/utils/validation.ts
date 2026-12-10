import { utf8ByteLength } from "./format";

const CREDENTIAL_FRAGMENTS = ["PASSWORD", "TOKEN", "SECRET", "CREDENTIAL"];
const RESERVED_ENV_KEYS = new Set([
  "PATH",
  "PATHEXT",
  "NODE_OPTIONS",
  "NODE_PATH",
  "COMSPEC",
  "SYSTEMROOT",
  "WINDIR",
  "HOME",
  "USERPROFILE",
  "PM2_HOME",
  "APP_TYPE",
  "PUPPETEER_EXECUTABLE_PATH",
  "PUPPETEER_SKIP_DOWNLOAD",
]);
const RESERVED_ENV_PREFIXES = ["LD_", "DYLD_", "GIT_", "TSUKIMI_"];
const RESERVED_WINDOWS_NAMES = /^(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$/i;

function hasControlCharacter(value: string): boolean {
  for (let i = 0; i < value.length; i++) {
    const code = value.charCodeAt(i);
    if (code <= 0x1f || code === 0x7f) return true;
  }
  return false;
}

export function validateRootPreference(value: string | null): string | null {
  if (value === null || value === "") return null;
  if (utf8ByteLength(value) > 4096) return "exceeds_4096_bytes";
  if (hasControlCharacter(value)) return "control_characters";
  if (value.startsWith("\\\\") || value.startsWith("//")) return "unc_or_device_path";

  let remainder = value;
  if (/^[A-Za-z]:[\\/]/.test(value)) {
    remainder = value.slice(3);
  } else if (value.startsWith("/")) {
    remainder = value.slice(1);
  }
  if (remainder === "") return null;
  const segments = remainder.split(/[\\/]/);
  for (const segment of segments) {
    if (!segment || segment === "." || segment === "..") return "invalid_segment";
    if (/[<>:"|?*]/.test(segment)) return "forbidden_chars";
    if (segment.endsWith(".") || segment.endsWith(" ")) return "trailing_dot_or_space";
    const stem = segment.split(".")[0] ?? "";
    if (RESERVED_WINDOWS_NAMES.test(stem)) return "reserved_device_name";
  }
  return null;
}

export function validateProxyUrl(value: string): string | null {
  if (!value.trim()) return "required";
  if (utf8ByteLength(value) > 2048) return "exceeds_2048_bytes";
  try {
    const parsed = new URL(value);
    if (!["http:", "https:", "socks5:", "socks5h:"].includes(parsed.protocol)) return "unsupported_scheme";
    if (!parsed.hostname) return "missing_host";
    if (parsed.username || parsed.password) return "userinfo_forbidden";
    if (parsed.search || parsed.hash) return "query_or_fragment_forbidden";
    if (parsed.pathname !== "" && parsed.pathname !== "/") return "path_forbidden";
    return null;
  } catch {
    return "invalid_url";
  }
}

export function validateArtifactOverrideUrl(value: string): string | null {
  if (!value.trim()) return "required";
  if (utf8ByteLength(value) > 8192) return "exceeds_8192_bytes";
  try {
    const parsed = new URL(value);
    if (parsed.protocol !== "https:") return "https_required";
    if (!parsed.hostname) return "missing_host";
    if (parsed.username || parsed.password) return "userinfo_forbidden";
    if (parsed.search || parsed.hash) return "query_or_fragment_forbidden";
    return null;
  } catch {
    return "invalid_url";
  }
}

export function validateOrdinaryEnvKey(name: string): string | null {
  if (!/^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(name)) return "invalid_identifier";
  const upper = name.toUpperCase();
  if (RESERVED_ENV_KEYS.has(upper) || RESERVED_ENV_PREFIXES.some((p) => upper.startsWith(p))) {
    return "reserved_env_key";
  }
  if (CREDENTIAL_FRAGMENTS.some((f) => upper.includes(f))) {
    return "credential_env_key";
  }
  return null;
}

export function validateRemoteUsername(username: string): string | null {
  if (username === "admin") return "reserved_admin";
  if (username.length < 3 || username.length > 48) return "length_3_48";
  if (!/^[a-z0-9_-]+$/.test(username)) return "lowercase_alnum_dash_underscore";
  return null;
}

export function validatePassword(password: string): string | null {
  const codePoints = Array.from(password).length;
  if (codePoints < 12) return "min_12_chars";
  if (utf8ByteLength(password) > 256) return "max_256_bytes";
  return null;
}

/**
 * Splits a string into UTF-8 chunks each strictly <= maxBytes without splitting code points.
 */
export function chunkUtf8Text(input: string, maxBytes = 4096): string[] {
  if (!input) return [];
  const encoder = new TextEncoder();
  if (encoder.encode(input).byteLength <= maxBytes) return [input];

  const chunks: string[] = [];
  let current = "";
  let currentBytes = 0;

  for (const ch of input) {
    const chBytes = encoder.encode(ch).byteLength;
    if (currentBytes + chBytes > maxBytes) {
      if (current) chunks.push(current);
      current = ch;
      currentBytes = chBytes;
    } else {
      current += ch;
      currentBytes += chBytes;
    }
  }
  if (current) chunks.push(current);
  return chunks;
}
