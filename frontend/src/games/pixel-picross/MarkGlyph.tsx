/** How a crossed cell looks, one small SVG per X-mark style (24-unit box). */
export default function MarkGlyph({ style }: { style: string }) {
  const common = { fill: "none", stroke: "currentColor", strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  let body;
  switch (style) {
    case "dot":
      body = <circle cx="12" cy="12" r="3.2" fill="currentColor" />;
      break;
    case "slash":
      body = <path d="M6 18 18 6" {...common} strokeWidth="2.6" />;
      break;
    case "small":
      body = <path d="M9 9l6 6M15 9l-6 6" {...common} strokeWidth="2.4" />;
      break;
    case "sketchy":
      body = <path d="M6.5 7.2c3.4 3 6.8 6.4 10.8 10.2M17.2 6.4c-2.6 3.6-6.6 7.6-10.6 11" {...common} strokeWidth="2" />;
      break;
    case "stamp":
      body = (
        <>
          <rect x="4.5" y="4.5" width="15" height="15" rx="2" {...common} strokeWidth="1.8" />
          <path d="M8.5 8.5l7 7M15.5 8.5l-7 7" {...common} strokeWidth="2.2" />
        </>
      );
      break;
    case "star":
      body = <path d="M12 5l2.1 4.4 4.8.6-3.5 3.3.9 4.7L12 15.7 7.7 18l.9-4.7L5.1 10l4.8-.6z" fill="currentColor" />;
      break;
    case "wings":
      body = <path d="M12 10c-1-2-3.6-3.2-7-2.4 1.6 1.2 1.8 3 1.2 4.6 1.6-.6 3.2-.2 4 1.2L12 15l1.8-1.6c.8-1.4 2.4-1.8 4-1.2-.6-1.6-.4-3.4 1.2-4.6-3.4-.8-6 .4-7 2.4z" fill="currentColor" />;
      break;
    default:
      body = <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" {...common} strokeWidth="2.6" />;
  }
  return (
    <svg viewBox="0 0 24 24" className="pp-glyph" aria-hidden="true" focusable="false">
      {body}
    </svg>
  );
}
