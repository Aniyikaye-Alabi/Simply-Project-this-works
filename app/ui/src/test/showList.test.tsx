import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import App from "../App";
import { dropTarget } from "../components/ShowList";
import en from "../i18n/en.json";
import { useShowList } from "../state/showListStore";
import { createFakeApi, row } from "./fakeApi";

function setup(initial = [] as ReturnType<typeof row>[]) {
  const fake = createFakeApi(initial);
  useShowList.setState({ api: fake.api, view: null, errors: [] });
  render(<App />);
  return fake;
}

const eyeFor = (name: string, shown: boolean) =>
  screen.getByRole("button", {
    name: (shown ? en["row.eyeHide"] : en["row.eyeShow"]).replace("{name}", name),
  });

function rowAt(index: number): HTMLElement {
  const found = screen.getAllByRole("listitem")[index];
  if (!found) throw new Error(`no row at ${index}`);
  return found;
}

beforeEach(() => {
  useShowList.setState({ view: null, errors: [] });
});

describe("empty state (ON-5)", () => {
  it("on_5_empty_list_says_drop_files_or_press_add", async () => {
    setup();
    expect(await screen.findByText(en["list.empty"])).toBeInTheDocument();
    expect(screen.getByRole("button", { name: en["list.addHint"] })).toBeEnabled();
  });

  it("sl_7_preview_shows_standby_when_nothing_is_on", async () => {
    setup();
    await screen.findByText(en["list.empty"]);
    expect(screen.getAllByText(en["preview.standby"]).length).toBeGreaterThan(0);
  });
});

describe("show list rows (SL-3)", () => {
  it("sl_1_add_button_adds_pictures_with_the_eye_off", async () => {
    const fake = setup();
    await userEvent.click(await screen.findByRole("button", { name: en["list.addHint"] }));
    expect(await screen.findByText("Welcome.png")).toBeInTheDocument();
    expect(screen.getByText("Guest.jpg")).toBeInTheDocument();
    expect(fake.calls).toContain("addWithPicker");
    expect(eyeFor("Welcome.png", false)).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByText(en["badge.onScreen"])).not.toBeInTheDocument();
  });

  it("sl_3_each_row_has_a_handle_an_eye_and_a_remove_button", async () => {
    setup([row(1, "a.png")]);
    await screen.findByText("a.png");
    expect(screen.getByRole("button", { name: en["row.drag"].replace("{name}", "a.png") })).toBeEnabled();
    expect(eyeFor("a.png", false)).toBeEnabled();
    expect(screen.getByRole("button", { name: en["row.remove"].replace("{name}", "a.png") })).toBeEnabled();
  });

  it("sl_3_eye_has_a_tooltip_and_changes_shape_not_only_colour", async () => {
    setup([row(1, "a.png")]);
    await screen.findByText("a.png");
    const off = eyeFor("a.png", false);
    expect(off).toHaveAttribute("title", en["row.eyeTooltip"]);
    const slashOff = off.querySelectorAll("path").length;
    await userEvent.click(off);
    const on = await screen.findByRole("button", { name: en["row.eyeHide"].replace("{name}", "a.png") });
    expect(slashOff).toBeGreaterThan(on.querySelectorAll("path").length);
  });
});

describe("eye and badges (SL-5, SL-6)", () => {
  it("sl_5_eye_on_marks_the_row_on_screen_and_the_preview_names_it", async () => {
    const fake = setup([row(1, "a.png"), row(2, "b.png"), row(3, "c.png")]);
    await screen.findByText("a.png");
    await userEvent.click(eyeFor("b.png", false));
    await userEvent.click(eyeFor("c.png", false));

    expect(fake.calls).toContain("setVisible:2:true");
    expect(within(rowAt(1)).getByText(en["badge.onScreen"])).toBeInTheDocument();
    expect(within(rowAt(2)).getByText(en["badge.nextInLine"])).toBeInTheDocument();
    expect(await screen.findByText(en["preview.showing"].replace("{name}", "b.png"))).toBeInTheDocument();
  });

  it("sl_6_missing_file_with_eye_on_shows_a_not_available_badge", async () => {
    setup([
      row(1, "gone.png", { visible: true, state: "missing" }),
      row(2, "ok.png", { visible: true }),
    ]);
    await screen.findByText("gone.png");
    expect(within(rowAt(0)).getByText(en["badge.notAvailable"])).toBeInTheDocument();
    expect(within(rowAt(1)).getByText(en["badge.onScreen"])).toBeInTheDocument();
  });

  it("a3_all_eyes_off_returns_the_preview_to_standby", async () => {
    setup([row(1, "a.png", { visible: true })]);
    await screen.findByText(en["preview.showing"].replace("{name}", "a.png"));
    await userEvent.click(eyeFor("a.png", true));
    expect(await screen.findByText(en["preview.standby"], { selector: "p[role=status]" })).toBeInTheDocument();
  });

  it("sl_1_remove_takes_the_row_out", async () => {
    const fake = setup([row(1, "a.png"), row(2, "b.png")]);
    await screen.findByText("a.png");
    await userEvent.click(screen.getByRole("button", { name: en["row.remove"].replace("{name}", "a.png") }));
    expect(fake.calls).toContain("remove:1");
    expect(screen.queryByText("a.png")).not.toBeInTheDocument();
    expect(screen.getByText("b.png")).toBeInTheDocument();
  });
});

describe("errors are plain language (AGENTS.md section 4.2)", () => {
  it("shows_the_message_and_the_fix_and_can_be_dismissed", async () => {
    const fake = setup([row(1, "a.png")]);
    await screen.findByText("a.png");
    fake.failNext({ code: "item_not_found", message: "That item is no longer in the list.", suggestedFix: "Refresh the list and try again." });
    await userEvent.click(eyeFor("a.png", false));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("That item is no longer in the list.");
    expect(alert).toHaveTextContent("Refresh the list and try again.");
    await userEvent.click(screen.getByRole("button", { name: en["error.dismiss"] }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("unknown_failures_never_show_raw_text", async () => {
    const fake = setup([row(1, "a.png")]);
    await screen.findByText("a.png");
    fake.failNext(new Error("panicked at src/lib.rs:12: index out of bounds"));
    await userEvent.click(eyeFor("a.png", false));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(en["error.genericMessage"]);
    expect(alert).not.toHaveTextContent(/panicked|lib\.rs/);
  });

  it("outside_the_app_the_list_explains_what_to_do", async () => {
    useShowList.setState({ view: null, errors: [] });
    const { tauriApi } = await import("../api/showListApi");
    useShowList.setState({ api: tauriApi });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent(en["error.noAppFix"]);
  });
});

describe("reorder (SL-4)", () => {
  const rows = [row(1, "a"), row(2, "b"), row(3, "c")];

  it("sl_4_drop_target_is_the_index_of_the_row_dropped_on", () => {
    expect(dropTarget(rows, 3, 1)).toEqual({ from: 2, to: 0 });
    expect(dropTarget(rows, 1, 3)).toEqual({ from: 0, to: 2 });
  });

  it("sl_4_nothing_moves_when_dropped_on_itself_or_outside", () => {
    expect(dropTarget(rows, 2, 2)).toBeNull();
    expect(dropTarget(rows, 2, undefined)).toBeNull();
    expect(dropTarget(rows, 99, 1)).toBeNull();
    expect(dropTarget(rows, 1, 99)).toBeNull();
  });

  it("sl_4_commit_move_calls_rust_once_and_shows_the_new_order", async () => {
    const fake = createFakeApi(rows);
    useShowList.setState({ api: fake.api, view: null, errors: [] });
    await useShowList.getState().load();
    await useShowList.getState().commitMove(2, 0);
    expect(fake.calls.filter((c) => c.startsWith("move"))).toEqual(["move:2:0"]);
    expect(useShowList.getState().view?.rows.map((r) => r.name)).toEqual(["c", "a", "b"]);
  });

  it("sl_4_a_failed_move_reloads_the_real_order_and_explains", async () => {
    const fake = createFakeApi(rows);
    useShowList.setState({ api: fake.api, view: null, errors: [] });
    await useShowList.getState().load();
    fake.failNext({ code: "position_out_of_range", message: "That spot isn't in the list any more.", suggestedFix: "Refresh the list and try again." });
    await useShowList.getState().commitMove(2, 0);
    expect(useShowList.getState().view?.rows.map((r) => r.name)).toEqual(["a", "b", "c"]);
    expect(useShowList.getState().errors).toHaveLength(1);
  });

  it("sl_4_drag_handles_are_reachable_by_keyboard", async () => {
    setup(rows);
    await screen.findByText("a");
    const handle = screen.getByRole("button", { name: en["row.drag"].replace("{name}", "a") });
    handle.focus();
    expect(handle).toHaveFocus();
    expect(handle).toHaveAttribute("aria-roledescription");
  });
});

describe("video controls (SL-8)", () => {
  const video = (extra = {}) =>
    row(1, "talk.mp4", {
      kind: "video",
      path: "C:\\clips\\talk.mp4",
      playback: { paused: false, looped: false, muted: false, volume: 100 },
      ...extra,
    });

  it("sl_8_pause_loop_and_mute_buttons_send_one_change_each", async () => {
    const fake = setup([video()]);
    await screen.findByText("talk.mp4");
    await userEvent.click(screen.getByRole("button", { name: en["video.pause"].replace("{name}", "talk.mp4") }));
    await userEvent.click(screen.getByRole("button", { name: en["video.loop"].replace("{name}", "talk.mp4") }));
    await userEvent.click(screen.getByRole("button", { name: en["video.mute"].replace("{name}", "talk.mp4") }));
    expect(fake.calls.filter((c) => c.startsWith("setVideo"))).toEqual([
      'setVideo:1:{"paused":true}',
      'setVideo:1:{"looped":true}',
      'setVideo:1:{"muted":true}',
    ]);
  });

  it("sl_8_a_paused_video_offers_play_and_shows_the_pressed_state", async () => {
    setup([video({ playback: { paused: true, looped: true, muted: false, volume: 50 } })]);
    const play = await screen.findByRole("button", { name: en["video.play"].replace("{name}", "talk.mp4") });
    expect(play).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: en["video.loop"].replace("{name}", "talk.mp4") })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("sl_8_skip_buttons_jump_ten_seconds_either_way", async () => {
    const fake = setup([video()]);
    await screen.findByText("talk.mp4");
    const back = en["video.back"].replace("{name}", "talk.mp4").replace("{seconds}", "10");
    const forward = en["video.forward"].replace("{name}", "talk.mp4").replace("{seconds}", "10");
    await userEvent.click(screen.getByRole("button", { name: back }));
    await userEvent.click(screen.getByRole("button", { name: forward }));
    expect(fake.calls.filter((c) => c.startsWith("skipVideo"))).toEqual(["skipVideo:1:-10", "skipVideo:1:10"]);
  });

  it("sl_8_the_volume_slider_is_labelled_and_off_while_muted", async () => {
    setup([video({ playback: { paused: false, looped: false, muted: true, volume: 70 } })]);
    const slider = await screen.findByRole("slider", { name: en["video.volume"].replace("{name}", "talk.mp4") });
    expect(slider).toBeDisabled();
  });

  it("sl_8_pictures_and_windows_get_no_video_controls", async () => {
    setup([row(1, "a.png")]);
    await screen.findByText("a.png");
    expect(screen.queryByRole("group", { name: /Playback controls/ })).not.toBeInTheDocument();
  });
});

describe("videos (SL-2, SL-8)", () => {
  it("sl_8_a_video_row_shows_its_name_and_never_breaks_without_a_picture", async () => {
    setup([row(1, "talk.mp4", { kind: "video", path: "C:\\clips\\talk.mp4" })]);
    expect(await screen.findByText("talk.mp4")).toBeInTheDocument();
    expect(within(rowAt(0)).getByText(en["row.thumbMissing"])).toBeInTheDocument();
    expect(eyeFor("talk.mp4", false)).toBeEnabled();
  });
});
