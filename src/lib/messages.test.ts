import { describe, expect, it } from "vitest";
import type { Message } from "../api";
import { compareIds, emptyCache, merge, remove, START_INDEX, touch } from "./messages";

const m = (id: string, content = id): Message => ({
  id, content, channel_id: "1", guild_id: null, timestamp: "", edited_timestamp: null, type: 0,
  author: { id: "1", username: "a", global_name: null, avatar: null, bot: false },
  attachments: [], embeds: [], mentions: [], mention_everyone: false, referenced_message: null,
});

describe("messages", () => {
  it("orders snowflakes numerically", () => {
    expect(compareIds("9", "10")).toBeLessThan(0);
    expect(compareIds("1300000000000000002", "1300000000000000001")).toBeGreaterThan(0);
  });
  it("sorts and deduplicates", () => {
    const c = merge(merge(emptyCache(), [m("3"), m("2")]), [m("3", "edited"), m("4")]);
    expect(c.items.map((x) => x.id)).toEqual(["2", "3", "4"]);
    expect(c.items[1].content).toBe("edited");
  });
  it("moves firstIndex only for older messages", () => {
    let c = merge(emptyCache(), [m("10"), m("11")]);
    expect(c.firstIndex).toBe(START_INDEX);
    c = merge(c, [m("12")]);
    expect(c.firstIndex).toBe(START_INDEX);
    c = merge(c, [m("8"), m("9")]);
    expect(c.firstIndex).toBe(START_INDEX - 2);
  });
  it("removes deleted messages", () => {
    expect(remove(merge(emptyCache(), [m("1"), m("2")]), ["1"]).items.map((x) => x.id)).toEqual(["2"]);
  });
  it("evicts the least recently used channel", () => {
    let c = new Map();
    for (const id of ["a", "b", "c"]) c = touch(c, id, 2);
    expect([...c.keys()]).toEqual(["b", "c"]);
    expect([...touch(touch(c, "b", 2), "d", 2).keys()]).toEqual(["b", "d"]);
  });
});
