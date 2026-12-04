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

  it("lists ports in a tab tooltip, remote ones as remote", () => {
    expect(withPorts("t", { listening_ports: [3000] })).toBe("t · listening on 3000");
    expect(withPorts("t", { listening_ports: [80], machine: "m" })).toBe(
      "t · listening on 80 (remote)",
    );
  });
});
