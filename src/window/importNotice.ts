import { createContext, useContext } from "react";

/** What was last said of an import, or nothing. */
export type ImportSaid = { ok: boolean; words: string } | null;

/**
 * Held above the window that another profile replaces: an import can close the
 * profile it was asked from, and what it left out must still be read.
 */
export const ImportNoticeContext = createContext<readonly [ImportSaid, (said: ImportSaid) => void]>([
  null,
  () => {},
]);

export const useImportNotice = () => useContext(ImportNoticeContext);
