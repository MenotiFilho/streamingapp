/**
 * How a length of time is written in a caption, on both clients (#450): the
 * Home cards, the Title page's Resume and the Remote's strip say it one way.
 */

/** A whole duration in Marquee's short caption style (`31 min`, `1 h 51 min`). */
export function formatShortDuration(seconds: number): string {
  const totalMinutes = Math.max(1, Math.round(seconds / 60));
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours === 0) {
    return `${minutes} min`;
  }
  if (minutes === 0) {
    return `${hours} h`;
  }
  return `${hours} h ${minutes} min`;
}

/** The time left of a Video: `31 min left`, `2 h 20 min left`. */
export function timeLeftLabel(seconds: number): string {
  return `${formatShortDuration(seconds)} left`;
}
