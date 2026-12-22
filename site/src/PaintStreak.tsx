import streak from "./paint-streak.webp";

export function PaintStreak({ className }: { className: string }) {
  return <img src={streak} alt="" width={960} height={320} fetchPriority="high" className={className} />;
}
