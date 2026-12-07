import { Pipe, type PipeTransform } from "@angular/core";
import { renderMarkdown } from "../github/markdown";

/** An answer as sanitized HTML. Pure, so a new message does not render the older ones again. */
@Pipe({ name: "chatMarkdown" })
export class ChatMarkdown implements PipeTransform {
  transform(text: string): string {
    return renderMarkdown(text);
  }
}
