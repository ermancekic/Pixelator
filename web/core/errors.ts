/** An expected error with a stable code, as the export plan reports it. */
export class AppError extends Error {
  constructor(
    public code: string,
    message: string,
  ) {
    super(message);
  }
}
