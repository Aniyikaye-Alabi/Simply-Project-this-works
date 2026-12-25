import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "jest-axe";
import { describe, expect, it, vi } from "vitest";
import type { CaptureApi, PickerEntry, PickerList } from "../api/captureApi";
import { CapturePicker } from "../components/CapturePicker";
import { CapturePicture } from "../components/CapturePicture";
import { ShowList } from "../components/ShowList";
import en from "../i18n/en.json";
import { useShowList } from "../state/showListStore";
import { createFakeApi, row } from "./fakeApi";

const entry = (id: string, title: string, extra: Partial<PickerEntry> = {}): PickerEntry => ({
  id,
  title,
  app: null,
  width: 1920,
  height: 1080,
  blocked: null,
  ...extra,
});

const projector = entry("screen:P", "Projector", {
  blocked: {
    code: "capture_output_screen",
    message: "That screen is the one your audience sees.",
    suggestedFix: "Pick a different screen or a window.",
  },
});

const list: PickerList = {
  screens: [entry("screen:M", "Main screen"), projector],
  windows: [entry("window:1", "Slides", { app: "POWERPNT" }), entry("window:2", "Call", { app: "Zoom" })],
};

function fakeCapture(next: PickerList = list, previews: Record<string, string> = {}) {
  const asked: string[] = [];
  const added: string[] = [];
  const api: CaptureApi = {
    sources: async () => next,
    add: async (id) => {
      added.push(id);
      return { view: { rows: [row(7, "Slides", { kind: "capture", source: id })], onScreen: null }, errors: [] };
    },
    preview: async (id) => {
      asked.push(id);
      const url = previews[id];
      if (!url) throw new Error("no picture");
      return { dataUrl: url, width: 320, height: 180 };
    },
  };
  return { api, asked, added };
}

const png = "data:image/png;base64,AAAA";

describe("window and screen picker (CAP-1, CAP-3)", () => {
  it("cap_1_lists_screens_and_windows_in_two_groups", async () => {
    render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    expect(await screen.findByRole("group", { name: en["capture.screens"] })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: en["capture.windows"] })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Slides/ })).toBeEnabled();
    expect(screen.getByRole("radio", { name: /Call/ })).toBeEnabled();
  });

  it("cap_1_previews_load_and_a_missing_one_says_no_preview", async () => {
    const fake = fakeCapture(list, { "screen:M": png, "window:1": png });
    render(<CapturePicker api={fake.api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    await waitFor(() => expect(document.querySelectorAll("img").length).toBe(2));
    expect(await screen.findAllByText(en["capture.noPreview"])).not.toHaveLength(0);
  });

  it("cap_3_the_output_screen_is_blocked_with_a_reason_and_gets_no_preview_request", async () => {
    const fake = fakeCapture(list, { "screen:M": png });
    render(<CapturePicker api={fake.api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    const blocked = await screen.findByRole("radio", { name: /Projector/ });
    expect(blocked).toBeDisabled();
    expect(blocked).toHaveAccessibleDescription(/audience sees.*Pick a different screen/);
    await waitFor(() => expect(fake.asked).toContain("window:2"));
    expect(fake.asked).not.toContain("screen:P");
  });

  it("cap_1_one_pick_at_a_time_and_a_blocked_one_cannot_be_picked", async () => {
    render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    await userEvent.click(await screen.findByRole("radio", { name: /Slides/ }));
    await userEvent.click(screen.getByRole("radio", { name: /Call/ }));
    expect(screen.getByRole("radio", { name: /Call/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /Slides/ })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: /Projector/ }));
    expect(screen.getByRole("radio", { name: /Projector/ })).not.toBeChecked();
  });

  it("cap_1_empty_windows_explains_what_to_do", async () => {
    const only = fakeCapture({ screens: [entry("screen:M", "Main screen")], windows: [] });
    render(<CapturePicker api={only.api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    expect(await screen.findByText(en["capture.noWindows"])).toBeInTheDocument();
  });

  it("cap_1_a_failed_list_shows_the_reason_and_a_next_step", async () => {
    const api: CaptureApi = {
      sources: async () => {
        throw { code: "windows_unreadable", message: "Could not read your windows.", suggestedFix: "Try again." };
      },
      preview: async () => {
        throw new Error("unused");
      },
      add: async () => {
        throw new Error("unused");
      },
    };
    render(<CapturePicker api={api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read your windows. Try again.");
  });

  it("cap_1_refresh_asks_for_the_list_again", async () => {
    const sources = vi.fn(async () => list);
    const api: CaptureApi = {
      sources,
      preview: async () => ({ dataUrl: png, width: 1, height: 1 }),
      add: async () => ({ view: { rows: [], onScreen: null }, errors: [] }),
    };
    render(<CapturePicker api={api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
    await screen.findByRole("radio", { name: /Slides/ });
    await userEvent.click(screen.getByRole("button", { name: en["capture.refresh"] }));
    await waitFor(() => expect(sources).toHaveBeenCalledTimes(2));
  });

  it("ctl_keyboard_escape_closes_and_focus_starts_inside_the_dialog", async () => {
    const onClose = vi.fn();
    render(<CapturePicker api={fakeCapture().api} onClose={onClose} onAdd={() => undefined} liveMs={null} />);
    await screen.findByRole("radio", { name: /Slides/ });
    expect(screen.getByRole("dialog")).toContainElement(document.activeElement as HTMLElement);
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();
  });

  it("ctl_keyboard_up_and_down_move_between_rows_not_along_the_row", async () => {
    // A 2-column grid: Main screen | Projector(blocked) / Slides | Call.
    const places: Record<string, [number, number]> = { "Main screen": [0, 0], Slides: [0, 1], Call: [1, 1] };
    const spy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const hit = Object.entries(places).find(([name]) => this.textContent?.startsWith(name) || this.textContent?.includes(name));
      const [col, row] = hit ? hit[1] : [9, 9];
      return { left: col * 100, right: col * 100 + 90, top: row * 100, bottom: row * 100 + 90, width: 90, height: 90, x: col * 100, y: row * 100, toJSON: () => ({}) };
    });
    try {
      render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />);
      const main = await screen.findByRole("radio", { name: /Main screen/ });
      main.focus();
      await userEvent.keyboard("{ArrowDown}");
      expect(screen.getByRole("radio", { name: /Slides/ })).toHaveFocus();
      await userEvent.keyboard("{ArrowUp}");
      expect(main).toHaveFocus();
    } finally {
      spy.mockRestore();
    }
  });

  it("cap_1_add_needs_a_pick_then_hands_it_over_and_closes", async () => {
    const fake = fakeCapture();
    const onAdd = vi.fn();
    const onClose = vi.fn();
    render(<CapturePicker api={fake.api} onClose={onClose} onAdd={onAdd} liveMs={null} />);
    await screen.findByRole("radio", { name: /Slides/ });
    expect(screen.getByRole("button", { name: en["capture.add"] })).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: /Slides/ }));
    await userEvent.click(screen.getByRole("button", { name: en["capture.add"] }));
    expect(onAdd).toHaveBeenCalledWith("window:1");
    expect(onClose).toHaveBeenCalled();
  });

  it("cap_1_a_chosen_window_lands_in_the_list_with_the_eye_off", async () => {
    useShowList.setState({ api: createFakeApi().api, view: null, errors: [] });
    render(<ShowList capture={fakeCapture(list, { "window:1": png }).api} />);
    await userEvent.click(await screen.findByRole("button", { name: en["capture.open"] }));
    await userEvent.click(await screen.findByRole("radio", { name: /Slides/ }));
    await userEvent.click(screen.getByRole("button", { name: en["capture.add"] }));
    expect(await screen.findByRole("button", { name: "Show Slides" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("cap_4_a_minimised_window_row_says_so_and_a_closed_one_is_not_available", async () => {
    const rows = [
      row(1, "Call", { kind: "capture", source: "window:1", minimised: true, visible: true }),
      row(2, "Gone", { kind: "capture", source: "window:2", state: "unavailable", badge: "notAvailable", visible: true }),
    ];
    useShowList.setState({ api: createFakeApi(rows).api, view: null, errors: [] });
    render(<ShowList capture={null} />);
    expect(await screen.findByText(en["badge.minimised"])).toBeInTheDocument();
    expect(screen.getByText(en["badge.notAvailable"])).toBeInTheDocument();
  });

  it("a4_a_window_closed_while_its_eye_is_on_turns_not_available_without_any_click", async () => {
    let state: "ready" | "unavailable" = "ready";
    const call = () =>
      row(1, "Call", {
        kind: "capture",
        source: "window:1",
        visible: true,
        state,
        badge: state === "ready" ? "onScreen" : "notAvailable",
      });
    const api = createFakeApi().api;
    api.get = async () => ({ rows: [call()], onScreen: state === "ready" ? 1 : null });
    useShowList.setState({ api, view: null, errors: [] });
    render(<ShowList capture={null} pollMs={20} />);
    expect(await screen.findByText(en["badge.onScreen"])).toBeInTheDocument();
    state = "unavailable"; // the user closes the window; nobody touches the app
    expect(await screen.findByText(en["badge.notAvailable"])).toBeInTheDocument();
    expect(screen.queryByText(en["badge.onScreen"])).not.toBeInTheDocument();
  });

  it("a_failed_poll_keeps_the_list_and_shows_no_error", async () => {
    let fail = false;
    const api = createFakeApi([row(1, "Call", { kind: "capture", source: "window:1" })]).api;
    const get = api.get.bind(api);
    api.get = async () => {
      if (fail) throw new Error("hiccup");
      return get();
    };
    useShowList.setState({ api, view: null, errors: [] });
    render(<ShowList capture={null} pollMs={20} />);
    await screen.findByText("Call");
    fail = true;
    await new Promise((r) => setTimeout(r, 120));
    expect(screen.getByText("Call")).toBeInTheDocument();
    expect(useShowList.getState().errors).toEqual([]);
  });

  it("cap_4_a_captured_picture_keeps_the_last_frame_when_later_ones_fail", async () => {
    let calls = 0;
    const api: CaptureApi = {
      sources: async () => list,
      add: async () => ({ view: { rows: [], onScreen: null }, errors: [] }),
      preview: async () => {
        calls += 1;
        if (calls > 1) throw new Error("window minimised");
        return { dataUrl: png, width: 1, height: 1 };
      },
    };
    const { rerender } = render(<CapturePicture api={api} source="window:1" alt="Live" />);
    expect(await screen.findByRole("img", { name: "Live" })).toBeInTheDocument();
    rerender(<CapturePicture api={api} source="window:1" alt="Live" live={false} />);
    expect(screen.getByRole("img", { name: "Live" })).toBeInTheDocument();
  });

  it("the_button_opens_the_picker_from_the_show_list_and_close_returns", async () => {
    useShowList.setState({ api: createFakeApi().api, view: null, errors: [] });
    render(<ShowList capture={fakeCapture().api} />);
    await userEvent.click(await screen.findByRole("button", { name: en["capture.open"] }));
    expect(await screen.findByRole("dialog", { name: en["capture.title"] })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: en["capture.close"] }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("without_the_app_there_is_no_picker_button", async () => {
    useShowList.setState({ api: createFakeApi().api, view: null, errors: [] });
    render(<ShowList capture={null} />);
    await screen.findByText(en["list.empty"]);
    expect(screen.queryByRole("button", { name: en["capture.open"] })).not.toBeInTheDocument();
  });

  it("picker_has_no_axe_violations", async () => {
    const { container } = render(
      <CapturePicker api={fakeCapture(list, { "screen:M": png }).api} onClose={() => undefined} onAdd={() => undefined} liveMs={null} />,
    );
    await screen.findByRole("radio", { name: /Slides/ });
    expect((await axe(container)).violations).toEqual([]);
  });
});
