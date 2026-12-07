import { Injector } from "@angular/core";
import { describe, expect, it, vi } from "vitest";
import { FileTransfers } from "./file-transfers";
import { TauriBridge } from "./tauri";

function setup() {
  let progress: (p: { sent: number; total: number }) => void = () => {};
  const answers: {
    resolve: (paths: string[]) => void;
    reject: (e: unknown) => void;
  }[] = [];
  const invoke = vi.fn(
    () => new Promise<string[]>((resolve, reject) => answers.push({ resolve, reject })),
  );
  const channel = (handler: typeof progress) => ((progress = handler), "channel");
  const injector = Injector.create({
    providers: [FileTransfers, { provide: TauriBridge, useValue: { invoke, channel } }],
  });
  return {
    transfers: injector.get(FileTransfers),
    invoke,
    answers,
    report: (sent: number, total: number) => progress({ sent, total }),
  };
}

describe("FileTransfers (#1013)", () => {
  it("sends the files and shows the progress until they are there", async () => {
    const { transfers, invoke, answers, report } = setup();
    expect(transfers.label()).toBeNull();
    const sent = transfers.send("box", ["/home/me/a.png"]);
    expect(invoke).toHaveBeenCalledWith("remote_files_send", {
      machine: "box",
      paths: ["/home/me/a.png"],
      onProgress: "channel",
    });
    expect(transfers.label()).toBe("Sending a.png to box: 0%");
    report(1, 3);
    expect(transfers.label()).toBe("Sending a.png to box: 33%");
    answers[0].resolve(["/m/a.png"]);
    expect(await sent).toEqual(["/m/a.png"]);
    expect(transfers.label()).toBeNull();
  });

  it("clears the progress of a failed transfer and passes the reason on", async () => {
    const { transfers, answers } = setup();
    const sent = transfers.send("box", ["/a.png", "/b.png"]);
    expect(transfers.label()).toBe("Sending 2 files to box: 0%");
    answers[0].reject("disk full");
    await expect(sent).rejects.toBe("disk full");
    expect(transfers.label()).toBeNull();
  });
});
