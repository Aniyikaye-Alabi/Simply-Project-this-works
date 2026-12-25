import { describe, expect, it } from "vitest";
import { nextVertical, type CardBox } from "../components/pickerNav";

const box = (id: string, col: number, row: number): CardBox => ({
  id,
  left: col * 100,
  right: col * 100 + 90,
  top: row * 100,
  bottom: row * 100 + 90,
});

// Two rows of three, then a lone card in a third row (a different group).
const cards = [box("a", 0, 0), box("b", 1, 0), box("c", 2, 0), box("d", 0, 1), box("e", 1, 1), box("f", 0, 2)];

describe("picker arrow keys (CTL keyboard)", () => {
  it("down_moves_to_the_card_below_not_the_next_one_along", () => {
    expect(nextVertical(cards, "a", "down")).toBe("d");
    expect(nextVertical(cards, "b", "down")).toBe("e");
  });

  it("down_from_a_column_with_nothing_below_goes_to_the_nearest_card_in_the_next_row", () => {
    expect(nextVertical(cards, "c", "down")).toBe("e");
  });

  it("up_moves_to_the_card_above", () => {
    expect(nextVertical(cards, "e", "up")).toBe("b");
    expect(nextVertical(cards, "f", "up")).toBe("d");
  });

  it("at_the_top_or_bottom_it_stays_put", () => {
    expect(nextVertical(cards, "a", "up")).toBeNull();
    expect(nextVertical(cards, "f", "down")).toBeNull();
  });

  it("an_unknown_card_does_nothing", () => {
    expect(nextVertical(cards, "zzz", "down")).toBeNull();
  });
});
