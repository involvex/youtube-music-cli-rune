const TOKEN_STORAGE_KEY = "ymc-web-token";
const TOKEN_QUERY_PARAM = "token";
const TOKEN_SUBPROTOCOL_PREFIX = "ymc-token.";

let memoryToken: string | null = null;

function storeToken(token: string): void {
  memoryToken = token;
  try {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token);
  } catch {
    // Private mode / storage disabled: the in-memory copy still applies.
  }
}

export function getStoredToken(): string | null {
  if (memoryToken) {
    return memoryToken;
  }
  try {
    const stored = window.sessionStorage.getItem(TOKEN_STORAGE_KEY);
    if (stored) {
      memoryToken = stored;
    }
    return stored;
  } catch {
    return memoryToken;
  }
}

function tokenFromHash(hash: string): string | null {
  if (!hash.startsWith("#")) {
    return null;
  }
  return new URLSearchParams(hash.slice(1)).get(TOKEN_QUERY_PARAM);
}

function hashWithoutToken(hash: string): string {
  if (!hash.startsWith("#")) {
    return hash;
  }
  const params = new URLSearchParams(hash.slice(1));
  params.delete(TOKEN_QUERY_PARAM);
  const rest = params.toString();
  return rest ? `#${rest}` : "";
}

/**
 * Capture a `--web-auth` token from `?token=` or `#token=` in the page URL,
 * persist it for this tab, and strip it from the address bar so it does not
 * linger in history, screenshots, or referrers. Run before first render.
 */
export function captureTokenFromUrl(): string | null {
  if (typeof window === "undefined") {
    return null;
  }
  const url = new URL(window.location.href);
  const token =
    url.searchParams.get(TOKEN_QUERY_PARAM) ?? tokenFromHash(url.hash);
  if (!token) {
    return getStoredToken();
  }
  storeToken(token);
  url.searchParams.delete(TOKEN_QUERY_PARAM);
  url.hash = hashWithoutToken(url.hash);
  window.history.replaceState(null, "", url.toString());
  return token;
}

function base64UrlEncode(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary)
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

/**
 * Subprotocol offered on the WebSocket handshake when a token is stored.
 * Browsers cannot set an `Authorization` header on a WebSocket, and this
 * keeps the token out of the WebSocket URL (and any server access log).
 */
export function webSocketProtocols(): string[] | undefined {
  const token = getStoredToken();
  if (!token) {
    return undefined;
  }
  return [`${TOKEN_SUBPROTOCOL_PREFIX}${base64UrlEncode(token)}`];
}

/**
 * Append the stored token to a same-origin URL whose client cannot send
 * headers (the `<audio>` element behind `/audio`). When the server set its
 * session cookie on the initial `?token=` visit this is belt-and-braces for
 * `#token=` links, where the server never saw the token.
 */
export function appendTokenParam(url: string): string {
  const token = getStoredToken();
  if (!token) {
    return url;
  }
  const separator = url.includes("?") ? "&" : "?";
  return `${url}${separator}${TOKEN_QUERY_PARAM}=${encodeURIComponent(token)}`;
}
