/**
 * A pixel picture drawn as a small grid of colored squares: gallery
 * thumbnails and the reveal after a solve, where the colors develop from
 * the top-left corner (no sweep with reduced motion).
 */
interface Props {
  n: number;
  /** Color per cell, null = empty. */
  colors: readonly (string | null)[];
  /** Develop the colors in a diagonal sweep. */
  develop?: boolean;
  className?: string;
  label?: string;
}

export default function Picture({ n, colors, develop, className, label }: Props) {
  return (
    <div
      className={`pp-picture${develop ? " develop" : ""}${className ? ` ${className}` : ""}`}
      style={{ "--n": n } as React.CSSProperties}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      {colors.map((c, i) => (
        <span
          key={i}
          style={
            c
              ? ({ "--px": c, "--d": `${((Math.floor(i / n) + (i % n)) / (2 * n)) * 900}ms` } as React.CSSProperties)
              : undefined
          }
          className={c ? "on" : undefined}
        />
      ))}
    </div>
  );
}
