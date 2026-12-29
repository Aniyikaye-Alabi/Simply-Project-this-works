import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "jest-axe";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OutputApi, OutputStatus } from "../api/outputApi";
import { OutputBar } from "../components/OutputBar";
import en from "../i18n/en.json";
import { createDrawer, type Playback } from "../output/draw";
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

describe("videos on the output page (SL-8)", () => {
  function setupVideos() {
    const calls: string[] = [];
    const made: HTMLVideoElement[] = [];
    const proto = HTMLMediaElement.prototype;
    proto.play = function (this: HTMLMediaElement) {
      calls.push(`play ${this.getAttribute("src")}`);
      return Promise.resolve();
    };
    proto.pause = function (this: HTMLMediaElement) {
      calls.push(`pause ${this.getAttribute("src")}`);
    };
    proto.load = () => undefined;
    const real = document.createElement.bind(document);
    vi.spyOn(document, "createElement").mockImplementation((tag: string, options?: ElementCreationOptions) => {
      const element = real(tag, options);
      if (tag === "video") made.push(element as HTMLVideoElement);
      return element;
    });
    const root = real("div");
    const draw = createDrawer(root, (p) => p);
    return { calls, made, root, draw };
  }

  afterEach(() => vi.restoreAllMocks());

  it("sl_8_a_video_plays_only_once_its_first_picture_is_ready", () => {
    const { calls, made, root, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4" });
    expect(calls).toEqual([]);
    expect(root.childElementCount).toBe(0);
    made[0]?.dispatchEvent(new Event("loadeddata"));
    expect(root.querySelector("video")).toBe(made[0]);
    expect(calls).toEqual(["play a.mp4"]);
  });

  it("sl_8_a_video_pauses_when_covered_and_resumes_the_same_one_without_reloading", () => {
    const { calls, made, root, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4" });
    made[0]?.dispatchEvent(new Event("loadeddata"));
    Object.defineProperty(made[0], "readyState", { value: 4 });
    draw({ kind: "standby", path: null });
    expect(calls).toEqual(["play a.mp4", "pause a.mp4"]);
    expect(root.childElementCount).toBe(0);
    draw({ kind: "video", path: "a.mp4" });
    expect(made).toHaveLength(1);
    expect(root.querySelector("video")).toBe(made[0]);
    expect(calls).toEqual(["play a.mp4", "pause a.mp4", "play a.mp4"]);
  });

  it("sl_8_a_video_that_cannot_play_leaves_the_screen_black", () => {
    const { calls, made, root, draw } = setupVideos();
    draw({ kind: "video", path: "bad.mkv" });
    made[0]?.dispatchEvent(new Event("error"));
    expect(root.childElementCount).toBe(0);
    expect(calls.filter((c) => c.startsWith("play"))).toEqual([]);
  });

  const settings = (extra: Partial<Playback> = {}): Playback => ({
    paused: false,
    looped: false,
    muted: false,
    volume: 100,
    ...extra,
  });

  it("sl_8_settings_are_applied_when_the_video_starts", () => {
    const { calls, made, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4", playback: settings({ looped: true, muted: true, volume: 40 }) });
    made[0]?.dispatchEvent(new Event("loadeddata"));
    expect(made[0]?.loop).toBe(true);
    expect(made[0]?.muted).toBe(true);
    expect(made[0]?.volume).toBeCloseTo(0.4);
    expect(calls).toEqual(["play a.mp4"]);
  });

  it("sl_8_a_video_set_to_paused_is_shown_but_not_played", () => {
    const { calls, made, root, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4", playback: settings({ paused: true }) });
    made[0]?.dispatchEvent(new Event("loadeddata"));
    expect(root.querySelector("video")).toBe(made[0]);
    expect(calls).toEqual(["pause a.mp4"]);
  });

  it("sl_8_changing_settings_changes_the_same_video_without_reloading_it", () => {
    const { calls, made, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4", playback: settings() });
    made[0]?.dispatchEvent(new Event("loadeddata"));
    draw({ kind: "video", path: "a.mp4", playback: settings({ paused: true, volume: 10 }) });
    expect(made).toHaveLength(1);
    expect(calls).toEqual(["play a.mp4", "pause a.mp4"]);
    expect(made[0]?.volume).toBeCloseTo(0.1);
  });

  it("sl_8_skip_moves_the_playing_video_and_stays_inside_it", () => {
    const { made, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4", playback: settings() });
    const video = made[0] as HTMLVideoElement;
    Object.defineProperty(video, "duration", { value: 60, configurable: true });
    let time = 30;
    Object.defineProperty(video, "currentTime", {
      get: () => time,
      set: (v: number) => {
        time = v;
      },
      configurable: true,
    });
    draw.skip(10);
    expect(time).toBe(30); // nothing is playing until the first picture is ready
    video.dispatchEvent(new Event("loadeddata"));
    draw.skip(10);
    expect(time).toBe(40);
    draw.skip(-100);
    expect(time).toBe(0);
    draw.skip(500);
    expect(time).toBe(60);
  });
  it("sl_8_only_the_newest_video_shows_when_two_are_asked_for_quickly", () => {
    const { made, root, draw } = setupVideos();
    draw({ kind: "video", path: "a.mp4" });
    draw({ kind: "video", path: "b.mp4" });
    made[0]?.dispatchEvent(new Event("loadeddata"));
    expect(root.childElementCount).toBe(0);
    made[1]?.dispatchEvent(new Event("loadeddata"));
    expect(root.querySelector("video")).toBe(made[1]);
  });
});
