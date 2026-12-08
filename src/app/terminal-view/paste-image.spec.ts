import { describe, expect, it, vi } from "vitest";
import { dropFiles, pasteImage, type PasteIo } from "./paste-image";

function setup(over: Partial<PasteIo> = {}) {
  const io = {
    tauri: { invokeRaw: vi.fn(async () => "/cache/1.png") as never },
    notify: vi.fn(),
    remote: { machine: "box", tooOld: false },
    send: vi.fn(async (_machine: string, paths: readonly string[]) =>
      paths.map((p) => `/m/it's${p}`),
    ),
    controls: () => true,
    paste: vi.fn(),
    ...over,
  };
  return io;
}

describe("dropFiles on a remote pane (#1013)", () => {
  it("quotes for a POSIX shell, also a path that looks like one of Windows", async () => {
    const io = setup({ send: async () => ["C:\\O'Neil\\a b.png"] });
    await dropFiles(["/a b.png"], io);
    expect(io.paste).toHaveBeenCalledWith("'C:\\O'\\''Neil\\a b.png'");
  });

  it("sends the files and types the quoted paths of the machine", async () => {
    const io = setup();
    await dropFiles(["/a b.png", "/c.png"], io);
    expect(io.send).toHaveBeenCalledWith("box", ["/a b.png", "/c.png"]);
    expect(io.paste).toHaveBeenCalledWith(`'/m/it'\\''s/a b.png' '/m/it'\\''s/c.png'`);
    expect(io.notify).not.toHaveBeenCalled();
  });

  it("types nothing and says why when the transfer fails", async () => {
    const io = setup({
      send: vi.fn(async () => Promise.reject("x is a directory")),
    });
    await dropFiles(["/x"], io);
    expect(io.paste).not.toHaveBeenCalled();
    expect(io.notify).toHaveBeenCalledWith(expect.stringContaining("x is a directory"));
  });

  it("types nothing into a terminal that lost control meanwhile", async () => {
    let control = true;
    const io = setup({
      controls: () => control,
      send: async () => {
        control = false;
        return ["/m/a.png"];
      },
    });
    await dropFiles(["/a.png"], io);
    expect(io.paste).not.toHaveBeenCalled();
    expect(io.notify).toHaveBeenCalledWith(expect.stringContaining("read-only"));
  });

  it("sends nothing to a machine whose server is too old", async () => {
    const io = setup({ remote: { machine: "box", tooOld: true } });
    await dropFiles(["/a.png"], io);
    expect(io.send).not.toHaveBeenCalled();
    expect(io.notify).toHaveBeenCalledWith(expect.stringContaining("Update poimen-server on box"));
  });
});

describe("pasteImage on a remote pane (#1013)", () => {
  const blob = new Blob([new Uint8Array([1])]);

  it("sends nothing for a refused type", async () => {
    const io = setup();
    await pasteImage(blob, "image/svg+xml", io);
    expect(io.send).not.toHaveBeenCalled();
    expect(io.notify).toHaveBeenCalledWith(expect.stringContaining("png, jpeg, gif, webp"));
  });

  it("sends nothing for an image over the limit of the local save", async () => {
    const invokeRaw = vi.fn(async () => Promise.reject("the image is larger than 20 MiB"));
    const io = setup({ tauri: { invokeRaw: invokeRaw as never } });
    await pasteImage(blob, "image/png", io);
    expect(io.send).not.toHaveBeenCalled();
    expect(io.paste).not.toHaveBeenCalled();
    expect(io.notify).toHaveBeenCalledWith(expect.stringContaining("20 MiB"));
  });
});
