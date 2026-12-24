import type { Ref } from 'react';

/** A hidden file picker that a button opens through the ref. */
export function FileInput({
  ref,
  accept,
  onFile,
}: {
  ref: Ref<HTMLInputElement>;
  accept: string;
  onFile: (file: File) => void;
}) {
  return (
    <input
      ref={ref}
      type="file"
      accept={accept}
      hidden
      onChange={event => {
        const file = event.target.files?.[0];
        // Without this, choosing the same file again would not count as a change.
        event.target.value = '';
        if (file) onFile(file);
      }}
    />
  );
}
