import { markNavigation } from "../core/inputModality";
import { DeviceContext } from "./device";
import { MarqueeEntry } from "./marquee/MarqueeEntry";
import { mountWindow } from "./mount";
import { isTvPage, nativePort, tellFields, TvLink, tvTransport } from "./tvLink";

/**
 * The page the Host's window loads, and the TV's app from its own assets
 * (`index.html`): the ten-foot shell, over the link each of them has.
 */
if (isTvPage(window.location)) {
  const transport = tvTransport(nativePort(window));
  const link = new TvLink(transport);
  const device = { windowed: false, leave: transport.leave, systemKeyboard: transport.keyboard };
  tellFields(document, transport.field);
  // A TV has a remote and no pointer: focus is drawn from the first screen.
  markNavigation();
  mountWindow(
    <DeviceContext value={device}>
      <MarqueeEntry client={link} dataFiles={null} />
    </DeviceContext>,
  );
} else {
  mountWindow(<MarqueeEntry />);
}
