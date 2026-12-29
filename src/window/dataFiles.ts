import { createContext, useContext } from "react";

import {
  asDataFileError,
  type DataSummary,
  type ExportReport,
  type Imported,
  type PinQuestion,
} from "../core/dataFile";
import { tauriTransport } from "./tauriLink";
import type { Transport } from "./transport";

/**
 * The shell's Data file commands (ADR-0055). They are not Actions and not part
 * of `HostLink`, so the Remote has no way to ask for them. No path goes in: the
 * shell opens the system's dialog and keeps what it answers.
 */
export type DataFiles = {
  /** Begin an export with the sign-in: the PINs to ask. */
  beginExport: () => Promise<PinQuestion[]>;
  /** One try of one profile's PIN. */
  checkPin: (profile: string, pin: string) => Promise<void>;
  forgetExport: () => Promise<void>;
  /** Null where the system's dialog was closed without choosing. */
  save: (withCredentials: boolean, date: string) => Promise<ExportReport | null>;
  /** Null where the system's dialog was closed without choosing. */
  choose: () => Promise<DataSummary | null>;
  /** Import the file last summarised. */
  importChosen: () => Promise<Imported>;
  forget: () => Promise<void>;
};

export function dataFilesOver(transport: Transport): DataFiles {
  const ask = async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
    try {
      return await transport.invoke<T>(command, args);
    } catch (caught: unknown) {
      throw asDataFileError(caught);
    }
  };
  return {
    beginExport: () => ask("begin_export"),
    checkPin: (profile, pin) => ask("check_export_pin", { profile, pin }),
    forgetExport: () => ask("forget_export"),
    save: (withCredentials, date) => ask("export_data", { withCredentials, date }),
    choose: () => ask("choose_data_file"),
    importChosen: () => ask("import_data"),
    forget: () => ask("forget_data_file"),
  };
}

/** `null` where there are no file dialogs to ask: the Data file is not offered. */
export const DataFilesContext = createContext<DataFiles | null>(dataFilesOver(tauriTransport));

export const useDataFiles = () => useContext(DataFilesContext);
