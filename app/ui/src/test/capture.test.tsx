import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { axe } from "jest-axe";
import { describe, expect, it, vi } from "vitest";
import type { CaptureApi, PickerEntry, PickerList } from "../api/captureApi";
import { CapturePicker } from "../components/CapturePicker";
import { ShowList } from "../components/ShowList";
import en from "../i18n/en.json";
import { useShowList } from "../state/showListStore";
import { createFakeApi } from "./fakeApi";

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
  const api: CaptureApi = {
    sources: async () => next,
    preview: async (id) => {
      asked.push(id);
      const url = previews[id];
      if (!url) throw new Error("no picture");
      return { dataUrl: url, width: 320, height: 180 };
    },
  };
  return { api, asked };
}

const png = "data:image/png;base64,AAAA";

describe("window and screen picker (CAP-1, CAP-3)", () => {
  it("cap_1_lists_screens_and_windows_in_two_groups", async () => {
    render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} liveMs={null} />);
    expect(await screen.findByRole("group", { name: en["capture.screens"] })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: en["capture.windows"] })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Slides/ })).toBeEnabled();
    expect(screen.getByRole("radio", { name: /Call/ })).toBeEnabled();
  });

  it("cap_1_previews_load_and_a_missing_one_says_no_preview", async () => {
    const fake = fakeCapture(list, { "screen:M": png, "window:1": png });
    render(<CapturePicker api={fake.api} onClose={() => undefined} liveMs={null} />);
    await waitFor(() => expect(document.querySelectorAll("img").length).toBe(2));
    expect(await screen.findAllByText(en["capture.noPreview"])).not.toHaveLength(0);
  });

  it("cap_3_the_output_screen_is_blocked_with_a_reason_and_gets_no_preview_request", async () => {
    const fake = fakeCapture(list, { "screen:M": png });
    render(<CapturePicker api={fake.api} onClose={() => undefined} liveMs={null} />);
    const blocked = await screen.findByRole("radio", { name: /Projector/ });
    expect(blocked).toBeDisabled();
    expect(blocked).toHaveAccessibleDescription(/audience sees.*Pick a different screen/);
    await waitFor(() => expect(fake.asked).toContain("window:2"));
    expect(fake.asked).not.toContain("screen:P");
  });

  it("cap_1_one_pick_at_a_time_and_a_blocked_one_cannot_be_picked", async () => {
    render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} liveMs={null} />);
    await userEvent.click(await screen.findByRole("radio", { name: /Slides/ }));
    await userEvent.click(screen.getByRole("radio", { name: /Call/ }));
    expect(screen.getByRole("radio", { name: /Call/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /Slides/ })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: /Projector/ }));
    expect(screen.getByRole("radio", { name: /Projector/ })).not.toBeChecked();
  });

  it("cap_1_empty_windows_explains_what_to_do", async () => {
    const only = fakeCapture({ screens: [entry("screen:M", "Main screen")], windows: [] });
    render(<CapturePicker api={only.api} onClose={() => undefined} liveMs={null} />);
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
    };
    render(<CapturePicker api={api} onClose={() => undefined} liveMs={null} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read your windows. Try again.");
  });

  it("cap_1_refresh_asks_for_the_list_again", async () => {
    const sources = vi.fn(async () => list);
    const api: CaptureApi = { sources, preview: async () => ({ dataUrl: png, width: 1, height: 1 }) };
    render(<CapturePicker api={api} onClose={() => undefined} liveMs={null} />);
    await screen.findByRole("radio", { name: /Slides/ });
    await userEvent.click(screen.getByRole("button", { name: en["capture.refresh"] }));
    await waitFor(() => expect(sources).toHaveBeenCalledTimes(2));
  });

  it("ctl_keyboard_escape_closes_and_focus_starts_inside_the_dialog", async () => {
    const onClose = vi.fn();
    render(<CapturePicker api={fakeCapture().api} onClose={onClose} liveMs={null} />);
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
      render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} liveMs={null} />);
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

  it("cap_1_adding_is_not_offered_yet_and_says_so", async () => {
    render(<CapturePicker api={fakeCapture().api} onClose={() => undefined} liveMs={null} />);
    await screen.findByRole("radio", { name: /Slides/ });
    expect(screen.getByRole("button", { name: en["capture.add"] })).toBeDisabled();
    expect(screen.getByText(en["capture.soon"])).toBeInTheDocument();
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
      <CapturePicker api={fakeCapture(list, { "screen:M": png }).api} onClose={() => undefined} liveMs={null} />,
    );
    await screen.findByRole("radio", { name: /Slides/ });
    expect((await axe(container)).violations).toEqual([]);
  });
});
