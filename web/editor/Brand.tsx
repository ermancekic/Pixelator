/** The seven pixels of the logo and the name beside them. */
export function Brand({ titleId }: { titleId?: string }) {
  return (
    <>
      <span className="brand-mark">
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
      </span>
      <span id={titleId}>
        pixelator<span className="brand-dot">.</span>
      </span>
    </>
  );
}
