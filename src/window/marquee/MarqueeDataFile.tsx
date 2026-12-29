import { useEffect, useRef, useState } from "react";

import {
  DATA_CREDENTIALS_SWITCH,
  DATA_EXPORT,
  DATA_EXPORT_ABOUT,
  DATA_EXPORT_PRIVATE,
  DATA_EXPORT_PROFILES,
  DATA_PIN_SKIP,
  DATA_IMPORT,
  DATA_IMPORT_ABOUT,
  DATA_IMPORT_QUESTION,
  asDataFileError,
  explainDataFile,
  exportedNotice,
  importPlan,
  importedNotice,
  localDate,
  pinNote,
  pinTitle,
  type DataSummary,
  type Imported,
  type PinQuestion,
} from "../../core/dataFile";
import { Button } from "../../kit/Button";
import { Confirm } from "../../kit/Confirm";
import { ListRow } from "../../kit/ListRow";
import { useShell } from "../context";
import { useDataFiles } from "../dataFiles";
import { useImportNotice } from "../importNotice";
import { MarqueePinEntry } from "./MarqueePinEntry";

/**
 * The question before an import: what the file holds, what it replaces and what
 * it merges, with focus on Cancel. Leaving it any way without importing lets
 * the shell's file go. The Level, or the key gate, owns Back.
 */
export function ImportQuestion({
  summary,
  onImported,
  onRefused,
  onClose,
}: {
  summary: DataSummary;
  onImported: (taken: Imported) => void;
  /** A refusal that arrived after the question was left. */
  onRefused: (words: string) => void;
  onClose: () => void;
}) {
  // Drawn only where `windowSettingsCategories` or the gate offers it.
  const files = useDataFiles()!;
  const [refusal, setRefusal] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const open = useRef(true);
  /** An import is on its way or done: the file is not this question's to drop. */
  const taking = useRef(false);

  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
      // Deferred, so StrictMode's mount, unmount and mount drops nothing.
      queueMicrotask(() => {
        if (!open.current && !taking.current) {
          void files.forget();
        }
      });
    };
  }, [files]);

  const confirm = async () => {
    if (taking.current) {
      return;
    }
    taking.current = true;
    setRefusal(null);
    setWorking(true);
    try {
      const taken = await files.importChosen();
      onImported(taken);
      if (open.current) {
        onClose();
      }
    } catch (caught: unknown) {
      const words = explainDataFile(asDataFileError(caught));
      taking.current = false;
      if (open.current) {
        setRefusal(words);
        setWorking(false);
      } else {
        onRefused(words);
        void files.forget();
      }
    }
  };

  const plan = importPlan(summary);

  return (
    <Confirm
      title={DATA_IMPORT_QUESTION}
      confirmLabel={DATA_IMPORT}
      pending={working}
      onConfirm={() => void confirm()}
      // An import on its way cannot be called back.
      onCancel={() => {
        if (!taking.current) {
          onClose();
        }
      }}
      body={
        <>
          <p>{plan.holds}</p>
          <p>{plan.replaced}</p>
          <p>{plan.merged}</p>
          {plan.kept ? <p>{plan.kept}</p> : null}
          {refusal ? (
            <p role="alert" className="mq-confirm-error">
              {refusal}
            </p>
          ) : null}
        </>
      }
    />
  );
}

function ImportLevel(props: Omit<Parameters<typeof ImportQuestion>[0], "onClose">) {
  const { pop } = useShell();
  return <ImportQuestion {...props} onClose={pop} />;
}

/**
 * The PINs of an export with the sign-in, one profile at a time: each given or
 * left out, one try a press. Leaving it any way lets the shell's export go.
 */
function ExportPins({
  questions,
  onAsked,
  onStopped,
}: {
  questions: PinQuestion[];
  /** Every question was answered. */
  onAsked: () => void;
  /** The export cannot go on. */
  onStopped: (words: string) => void;
}) {
  const files = useDataFiles()!;
  const { pop } = useShell();
  const [at, setAt] = useState(0);
  const open = useRef(true);
  /** Asked out: the export is not this screen's to drop. */
  const done = useRef(false);

  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
      queueMicrotask(() => {
        if (!open.current && !done.current) {
          void files.forgetExport();
        }
      });
    };
  }, [files]);

  const question = questions[at]!;

  const next = () => {
    if (at + 1 < questions.length) {
      setAt(at + 1);
    } else {
      done.current = true;
      pop();
      onAsked();
    }
  };

  const check = async (pin: string) => {
    try {
      await files.checkPin(question.id, pin);
    } catch (caught: unknown) {
      const error = asDataFileError(caught);
      const words = explainDataFile(error, "export");
      if (open.current && (error.kind === "sign_in_again" || error.kind === "account_changed")) {
        pop();
        onStopped(words);
      }
      return words;
    }
    if (open.current) {
      next();
    }
    return null;
  };

  return (
    <div
      className="mq-profiles"
      data-region="export-pins"
      data-kind="branch"
      data-label={pinTitle(question)}
    >
      <MarqueePinEntry
        key={question.id}
        title={pinTitle(question)}
        note={pinNote(question)}
        check={check}
        onCancel={pop}
        skip={{ label: DATA_PIN_SKIP, onSkip: next }}
      />
    </div>
  );
}

type Said = { ok: boolean; words: string } | null;

function Told({ said }: { said: Said }) {
  if (!said) {
    return null;
  }
  return said.ok ? (
    <p className="mq-inline-status mq-data-words" role="status">
      {said.words}
    </p>
  ) : (
    <p className="mq-inline-refusal" role="alert">
      {said.words}
    </p>
  );
}

/** Settings' Your data: Export and Import (ADR-0055). */
export function DataPane() {
  const { push, snapshot } = useShell();
  const hasAccount = snapshot?.protection.stremioHeld ?? false;
  // Drawn only where `windowSettingsCategories` or the gate offers it.
  const files = useDataFiles()!;
  const [withCredentials, setWithCredentials] = useState(false);
  const [exported, setExported] = useState<Said>(null);
  const [imported, setImported] = useImportNotice();
  /** The system's dialog is the one thing open: a second press asks nothing. */
  const busy = useRef(false);
  const shown = useRef(true);

  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  const fail = (caught: unknown) =>
    setExported({ ok: false, words: explainDataFile(asDataFileError(caught), "export") });

  const write = async (signIn: boolean) => {
    busy.current = true;
    try {
      const report = await files.save(signIn, localDate(new Date()));
      if (report) {
        setExported({ ok: true, words: exportedNotice(report) });
      } else if (signIn) {
        void files.forgetExport();
      }
    } catch (caught: unknown) {
      fail(caught);
    }
    busy.current = false;
  };

  const save = async () => {
    if (busy.current) {
      return;
    }
    busy.current = true;
    setExported(null);
    if (!withCredentials) {
      return write(false);
    }
    let questions: PinQuestion[];
    try {
      questions = await files.beginExport();
    } catch (caught: unknown) {
      fail(caught);
      busy.current = false;
      return;
    }
    if (!shown.current) {
      void files.forgetExport();
    } else if (questions.length === 0) {
      return write(true);
    } else {
      push({
        id: "export-pins",
        name: pinTitle(questions[0]!),
        kind: "overlay",
        payload: {
          render: () => (
            <ExportPins
              questions={questions}
              onAsked={() => void write(true)}
              onStopped={(words) => setExported({ ok: false, words })}
            />
          ),
        },
      });
    }
    busy.current = false;
  };

  const choose = async () => {
    if (busy.current) {
      return;
    }
    busy.current = true;
    setImported(null);
    try {
      const summary = await files.choose();
      if (summary && !shown.current) {
        void files.forget();
      } else if (summary) {
        push({
          id: "confirm-import-data",
          name: DATA_IMPORT_QUESTION,
          kind: "overlay",
          payload: {
            render: () => (
              <ImportLevel
                summary={summary}
                onImported={(taken) =>
                  setImported({ ok: true, words: importedNotice(taken, summary, "settings") })
                }
                onRefused={(words) => setImported({ ok: false, words })}
              />
            ),
          },
        });
      }
    } catch (caught: unknown) {
      setImported({ ok: false, words: explainDataFile(asDataFileError(caught)) });
    }
    busy.current = false;
  };

  return (
    <div className="mq-settings-pane-inner" data-testid="settings-pane-your-data">
      <h2 className="mq-settings-cat-title">Your data</h2>

      <div
        className="mq-settings-section"
        data-region="settings-data-export"
        data-kind="branch"
        data-label="Export"
      >
        <h3 className="mq-settings-section-title">Export</h3>
        <p className="mq-settings-note">{DATA_EXPORT_ABOUT}</p>
        <p className="mq-settings-note">{DATA_EXPORT_PRIVATE}</p>
        {hasAccount ? <p className="mq-settings-note">{DATA_EXPORT_PROFILES}</p> : null}
        <div className="mq-settings-rows">
          <ListRow
            label={DATA_CREDENTIALS_SWITCH}
            checked={withCredentials}
            onToggle={setWithCredentials}
          />
        </div>
        <div className="mq-settings-actions">
          <Button kind="primary" size="md" onClick={() => void save()}>
            {DATA_EXPORT}
          </Button>
        </div>
        <Told said={exported} />
      </div>

      <div
        className="mq-settings-section"
        data-region="settings-data-import"
        data-kind="branch"
        data-label="Import"
      >
        <h3 className="mq-settings-section-title">Import</h3>
        <p className="mq-settings-note">{DATA_IMPORT_ABOUT}</p>
        <div className="mq-settings-actions">
          <Button kind="secondary" size="md" onClick={() => void choose()}>
            {DATA_IMPORT}
          </Button>
        </div>
        <Told said={imported} />
        {imported ? (
          <div className="mq-settings-actions">
            <Button kind="ghost" size="md" onClick={() => setImported(null)}>
              Dismiss
            </Button>
          </div>
        ) : null}
      </div>
    </div>
  );
}
