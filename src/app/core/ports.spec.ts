import { describe, expect, it } from "vitest";
import { portTags, portUrl, withPorts } from "./ports";

describe("ports (#1376)", () => {
  it("opens a local port on localhost", () => {
    expect(portUrl(3000)).toBe("http://localhost:3000");
    expect(portTags([{ listening_ports: [3000] }])[0].open).toBe("Open http://localhost:3000");
  });

  it("gives a remote port no link and says where it is", () => {
    const [tag] = portTags([{ listening_ports: [8080], machine: "build" }]);
    expect(tag.label).toBe(":8080 on build");
    expect(tag.open).toBeUndefined();
  });

  it("dedupes per machine, sorts and skips invalid ports", () => {
    const tags = portTags([
      { listening_ports: [5173, 3000, 0, 70000] },
      { listening_ports: [3000] },
      { listening_ports: [3000], machine: "m" },
    ]);
    expect(tags.map((t) => t.label)).toEqual([":3000", ":5173", ":3000 on m"]);
  });

  it("adds nothing without ports", () => {
    expect(portTags([{}, { listening_ports: [] }])).toEqual([]);
    expect(withPorts("title", {})).toBe("title");
    expect(withPorts("title", undefined)).toBe("title");
  });

  it("names every port of a tab tooltip up to three", () => {
    expect(withPorts("t", { listening_ports: [5173, 3000, 4200] })).toBe(
      "t · listening on 3000, 4200, 5173",
    );
  });

  it("names the first three ports of a tab tooltip and counts the others (#2433)", () => {
    expect(withPorts("t", { listening_ports: [3000, 4200, 5173, 9000] })).toBe(
      "t · listening on 3000, 4200, 5173 and 1 more",
    );
    expect(
      withPorts("t", {
        listening_ports: [9004, 9003, 9002, 9001, 9000, 5173, 4200, 3000],
      }),
    ).toBe("t · listening on 3000, 4200, 5173 and 5 more");
  });

  it("keeps the remote mark in a shortened tooltip", () => {
    expect(withPorts("t", { listening_ports: [80, 81, 82, 83], machine: "m" })).toBe(
      "t · listening on 80 (remote), 81 (remote), 82 (remote) and 1 more",
    );
  });

  it("lists ports in a tab tooltip, remote ones as remote", () => {
    expect(withPorts("t", { listening_ports: [3000] })).toBe("t · listening on 3000");
    expect(withPorts("t", { listening_ports: [80], machine: "m" })).toBe(
      "t · listening on 80 (remote)",
    );
  });
});
