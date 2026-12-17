import { describe, expect, it } from "vitest";
import config from "../../../src-tauri/tauri.conf.json";
import control from "../../index.html?raw";
import output from "../../output.html?raw";
import identify from "../../identify.html?raw";

// The window enforces both policies, so anything the page's copy leaves out is blocked.
// That once stopped pictures and previews from loading.
describe("page security policy", () => {
  it("sl_7_matches_the_app_policy_so_pictures_are_not_blocked", () => {
    for (const page of [control, output, identify]) {
    const doc = new DOMParser().parseFromString(page, "text/html");
    const meta = doc.querySelector('meta[http-equiv="Content-Security-Policy"]');
    expect(meta?.getAttribute("content")).toBe(config.app.security.csp);
    }
  });
});
