import { useId } from "react";

import { LIBRARY_LABELS, titleStub } from "../../core/libraryMembership";
import { useLibraryControl } from "../../core/react/useLibrary";
import type { OpenablePreview } from "../../core/title";
import type { Title } from "../../core/wire";
import { Button } from "../../kit/Button";
import { SwapLabel } from "../../kit/SwapLabel";
import { useShell } from "../context";
import { useSignInLevel } from "./MarqueeSignInLevel";

/** The Title page's Library control, and why it failed beside it (#553). */
export function MarqueeLibraryButton({
  title,
  preview,
}: {
  title: Title;
  preview?: OpenablePreview | null;
}) {
  const { snapshot, session } = useShell();
  const signIn = useSignInLevel();
  const { control, press } = useLibraryControl(session, snapshot, title, { opened: true });
  const said = useId();

  return (
    <>
      <Button
        kind="secondary"
        size="lg"
        icon="bookmark"
        iconWeight={control.saved ? "fill" : "regular"}
        pending={control.pending}
        aria-describedby={said}
        data-testid="title-library"
        onClick={() =>
          void press(titleStub(title, preview?.name ?? title.id, preview?.poster), signIn)
        }
      >
        <SwapLabel labels={LIBRARY_LABELS} current={control.label} />
      </Button>
      <span id={said} className="mq-said" role="status">
        {control.state}
      </span>
      {control.line ? (
        <p className="mq-title-library-line" role="alert">
          {control.line}
        </p>
      ) : null}
    </>
  );
}
