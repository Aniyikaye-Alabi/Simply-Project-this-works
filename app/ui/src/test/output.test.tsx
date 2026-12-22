import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "jest-axe";
import { describe, expect, it } from "vitest";
import type { OutputApi, OutputStatus } from "../api/outputApi";
import { OutputBar } from "../components/OutputBar";
import en from "../i18n/en.json";
import { createDrawer } from "../output/draw";
import { useShowList } from "../state/showListStore";

function fakeOutput(first: OutputStatus) {
  let now = first;
  const api: OutputApi = {
    status: async () => now,
    start: async () => (now = { ...now, state: "live" }),
    stop: async () => (now = { ...now, state: "off" }),
    choose: async (selectedId) => (now = { ...now, selectedId }),
    identify: async () => undefined,
    extendScreens: async () => (now = { ...off }),
    openDisplaySettings: async () => undefined,
  };
  return api;
}

const screenAt = (id: string, number: number, name: string, isThisScreen = false) => ({
  id,
  number,
  name,
  width: 1920,
  height: 1080,
  isThisScreen,
});

const off: OutputStatus = {
  state: "off",
  selectedId: "P",
  screens: [screenAt("L", 1, "Main screen", true), screenAt("P", 2, "Projector"), screenAt("T", 3, "TV")],
  reason: null,
};

describe("show on bar (OUT-1, CTL-4)", () => {
  it("out_1_one_click_starts_and_stops_showing", async () => {
    render(<OutputBar api={fakeOutput(off)} />);
    await userEvent.click(await screen.findByRole("button", { name: en["output.start"] }));
    expect(await screen.findByText(/LIVE on Projector/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: en["output.stop"] }));
    expect(await screen.findByRole("button", { name: en["output.start"] })).toBeEnabled();
  });

  it("a6_with_no_second_screen_start_is_disabled_and_explained", async () => {
    render(<OutputBar api={fakeOutput({ ...off, selectedId: null, screens: [] })} />);
    expect(await screen.findByText(en["output.noProjector"])).toBeInTheDocument();
    expect(screen.getByRole("button", { name: en["output.start"] })).toBeDisabled();
  });

  it("out_5_paused_says_why_and_can_be_stopped", async () => {
    const reason = { code: "display_disconnected", message: "Not connected.", suggestedFix: "Plug it back in." };
    render(<OutputBar api={fakeOutput({ ...off, state: "paused", reason })} />);
    expect(await screen.findByRole("status")).toHaveTextContent("Paused. Not connected. Plug it back in.");
    expect(screen.getByRole("button", { name: en["output.stop"] })).toBeEnabled();
  });

  it("out_6_a_refused_start_is_reported_in_plain_words", async () => {
    useShowList.setState({ errors: [] });
    const refused = { code: "display_is_control_screen", message: "The audience would see this app.", suggestedFix: "Pick another screen." };
    const api = { ...fakeOutput(off), start: () => Promise.reject(refused) };
    render(<OutputBar api={api} />);
    await userEvent.click(await screen.findByRole("button", { name: en["output.start"] }));
    expect(useShowList.getState().errors).toEqual([refused]);
  });

  it("out_2_lists_every_screen_and_switches_on_pick", async () => {
    render(<OutputBar api={fakeOutput(off)} />);
    const list = await screen.findByRole("combobox", { name: en["output.label"] });
    expect(screen.getAllByRole("option")).toHaveLength(3);
    expect(screen.getByRole("option", { name: /Main screen.*this screen/ })).toBeInTheDocument();
    await userEvent.selectOptions(list, "T");
    expect(list).toHaveValue("T");
  });

  it("out_2_identify_is_off_while_showing", async () => {
    render(<OutputBar api={fakeOutput({ ...off, state: "live" })} />);
    expect(await screen.findByRole("button", { name: en["output.identify"] })).toBeDisabled();
  });

  it("out_3_extending_replaces_the_card_with_the_second_screen", async () => {
    const one = { ...off, selectedId: null, screens: [screenAt("L", 1, "Main screen", true)] };
    render(<OutputBar api={fakeOutput(one)} />);
    await userEvent.click(await screen.findByRole("button", { name: en["output.extend"] }));
    expect(await screen.findByRole("option", { name: /Projector/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: en["output.extend"] })).not.toBeInTheDocument();
  });

  it("out_3_a_failed_extend_is_explained_and_settings_stay_available", async () => {
    useShowList.setState({ errors: [] });
    const failed = { code: "extend_failed", message: "Windows could not extend your screens.", suggestedFix: "Open Display settings." };
    const api = { ...fakeOutput({ ...off, selectedId: null, screens: [] }), extendScreens: () => Promise.reject(failed) };
    render(<OutputBar api={api} />);
    await userEvent.click(await screen.findByRole("button", { name: en["output.extend"] }));
    expect(useShowList.getState().errors).toEqual([failed]);
    expect(screen.getByRole("button", { name: en["output.settings"] })).toBeEnabled();
  });

  it("has_no_axe_violations", async () => {
    const { container } = render(<OutputBar api={fakeOutput(off)} />);
    await screen.findByRole("button", { name: en["output.start"] });
    expect((await axe(container)).violations).toEqual([]);
  });
});

describe("output page (OUT-4)", () => {
  it("sl_7_standby_is_empty_black_and_replaces_a_picture", () => {
    const root = document.createElement("div");
    root.append(document.createElement("img"));
    const draw = createDrawer(root, (p) => p);
    draw({ kind: "image", path: "a.png" });
    draw({ kind: "standby", path: null });
    expect(root.childElementCount).toBe(0);
  });
});
