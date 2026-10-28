/**
 * The browser's side of the API.
 *
 * Returns failures rather than throwing them, because every caller here is a form
 * that needs to render the problem next to the field it belongs to. `details` is the
 * per-field map the server sends on a 422.
 */

export interface ApiFailure {
  readonly code: string;
  readonly message: string;
  readonly details?: Record<string, string>;
}

export type ApiResult<T> =
  | { readonly ok: true; readonly data: T }
  | { readonly ok: false; readonly error: ApiFailure };

export async function get<T>(path: string): Promise<ApiResult<T>> {
  return send<T>("GET", path);
}

export async function post<T>(path: string, body?: unknown): Promise<ApiResult<T>> {
  return send<T>("POST", path, body);
}

export async function put<T>(path: string, body?: unknown): Promise<ApiResult<T>> {
  return send<T>("PUT", path, body);
}

export async function patch<T>(path: string, body?: unknown): Promise<ApiResult<T>> {
  return send<T>("PATCH", path, body);
}

export async function del<T>(path: string): Promise<ApiResult<T>> {
  return send<T>("DELETE", path);
}

async function send<T>(method: string, path: string, body?: unknown): Promise<ApiResult<T>> {
  let response: Response;

  try {
    response = await fetch(path, {
      method,
      headers: { "Content-Type": "application/json" },
      // Same-origin so the session cookies travel; the API checks Origin on mutations.
      credentials: "same-origin",
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
  } catch {
    return {
      ok: false,
      error: { code: "offline", message: "Could not reach Ryokai. Check your connection." },
    };
  }

  const text = await response.text();
  const payload: unknown = text === "" ? {} : safeParse(text);

  if (!response.ok) {
    const error = (payload as { error?: ApiFailure }).error;
    return {
      ok: false,
      error: error ?? { code: "internal_error", message: "Something went wrong." },
    };
  }

  return { ok: true, data: payload as T };
}

function safeParse(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return {};
  }
}
