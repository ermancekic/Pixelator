import { serverMessage, t } from './i18n';

/** Asks the service. A failure throws its message in the interface language, with the HTTP status as `status`. */
export async function api<T>(path: string, body?: unknown, method = body ? 'POST' : 'GET'): Promise<T> {
  const response = await fetch(`/api${path}`, {
    method,
    headers: body ? { 'Content-Type': 'application/json' } : undefined,
    body: body instanceof Blob ? body : body ? JSON.stringify(body) : undefined,
  });
  const data = await response.json();
  if (!response.ok)
    throw Object.assign(
      new Error(
        data.error?.message
          ? serverMessage(data.error.message)
          : t('Anfrage fehlgeschlagen ({status})', { status: response.status }),
      ),
      { status: response.status },
    );
  return data as T;
}

/** An ID for a request or a new layer. */
export const newId = () => crypto.randomUUID();
