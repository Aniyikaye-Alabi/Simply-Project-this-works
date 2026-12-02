import { render, screen } from "@testing-library/react";
import { axe } from "jest-axe";
import { describe, expect, it } from "vitest";
import App from "../App";
import { useShowList } from "../state/showListStore";
import { createFakeApi, row } from "./fakeApi";

describe("accessibility", () => {
  it("shell_has_no_axe_violations", async () => {
    useShowList.setState({ api: createFakeApi().api, view: null, errors: [] });
    const { container } = render(<App />);
    await screen.findByText("Drop files here, or press Add");
    const results = await axe(container);
    expect(results.violations).toEqual([]);
  });

  it("show_list_with_rows_has_no_axe_violations", async () => {
    const fake = createFakeApi([
      row(1, "a.png", { visible: true }),
      row(2, "b.png", { visible: true }),
      row(3, "gone.png", { visible: true, state: "missing" }),
    ]);
    useShowList.setState({ api: fake.api, view: null, errors: [] });
    const { container } = render(<App />);
    await screen.findByText("a.png");
    const results = await axe(container);
    expect(results.violations).toEqual([]);
  });
});
