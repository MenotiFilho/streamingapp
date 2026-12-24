import type { Title } from "../wire";

/** A Title's facts as they are where nobody said them: what a test's Title spreads in. */
export const NO_TITLE_FACTS: Pick<
  Title,
  "ratings" | "certification" | "tagline" | "cast" | "directors" | "writers"
> = {
  ratings: [],
  certification: null,
  tagline: null,
  cast: [],
  directors: [],
  writers: [],
};
