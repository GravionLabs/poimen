# Helix recipes

Inputs: [components.md](components.md). Forms are Signal Forms (`@angular/forms/signals`); Reactive Forms stay in existing code.

## Labelled field with hint and error

```html
<hx-field label="Project name" hint="Shown in the sidebar">
  <input hx-input [formField]="form.name" fluid />
</hx-field>
```

`hx-field` writes the label and the ARIA wiring; write no `<label for>` or `aria-describedby`. From the field state it takes the required marker (a `required()` rule) and the error text (the `message` of the first error, shown after touch), so set neither `required` nor `[error]`.

In existing Reactive Forms code the same field binds with `formControlName="name"` (`ReactiveFormsModule`); their errors carry no text, so set `[error]`.

## Form: one primary action, saving state, focus, Enter and Esc

```ts
import {
  Component,
  ElementRef,
  afterNextRender,
  inject,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { FormField, form, required, submit, validate } from '@angular/forms/signals';
import { HxButton, HxField, HxInput } from '@gravionlabs/helix-ui';

@Component({
  selector: 'app-project-form',
  imports: [FormField, HxButton, HxField, HxInput],
  templateUrl: './project-form.html',
})
export class ProjectForm {
  private readonly projects = inject(ProjectService);
  readonly cancelled = output<void>();
  readonly model = signal({ name: '' });
  readonly form = form(this.model, (path) => {
    required(path.name, { message: 'Enter a name' });
    validate(path.name, ({ value }) =>
      value() && !value().trim() ? { kind: 'blank', message: 'Enter more than spaces' } : undefined,
    );
  });
  private readonly first = viewChild.required<ElementRef<HTMLInputElement>>('first');

  constructor() {
    afterNextRender(() => this.first().nativeElement.focus());
  }

  save(event: Event): void {
    event.preventDefault();
    submit(this.form, async () => {
      await this.projects.create(this.model());
    });
  }
}
```

```html
<form novalidate (submit)="save($event)" (keydown.escape)="cancelled.emit()">
  <hx-field label="Name">
    <input #first hx-input [formField]="form.name" />
  </hx-field>
  <button hx-button type="button" variant="text" severity="secondary" (click)="cancelled.emit()">
    Cancel
  </button>
  <button hx-button type="submit" [loading]="form().submitting()">Save</button>
</form>
```

- `submit()` marks every field touched, so their errors show, and runs the action only when the form is valid; `submitting()` is true until the action settles.
- `preventDefault()` stops the page reload; `novalidate` keeps the browser from blocking the submit for the native `required` that `[formField]` writes.
- Enter submits through the one `type="submit"` button; every other button is `type="button"`.
- `[loading]` ignores clicks, including the click Enter triggers, and keeps the focus; do not also set `disabled`.

## Dialog with footer actions

```html
<hx-dialog [(visible)]="open" header="Rename project" size="md">
  <form id="rename" novalidate (submit)="save($event)">
    <hx-field label="Name">
      <input hx-input [formField]="form.name" />
    </hx-field>
  </form>
  <button
    hxDialogFooter
    hx-button
    type="button"
    variant="text"
    severity="secondary"
    (click)="open.set(false)"
  >
    Cancel
  </button>
  <button hxDialogFooter hx-button type="submit" form="rename" [loading]="form().submitting()">
    Save
  </button>
</hx-dialog>
```

- `open` is a `signal(false)`, `form` and `save()` are those of the form recipe; add `HxDialog` to `imports`.
- The footer is outside the form: `form="rename"` keeps Enter and submit working.
- The first control gets the focus, Escape closes (`closeOnEscape`); no code for either.

A component opened in a dialog has no footer slot: its template holds the form and the action row.

```ts
const ref = this.dialogs.open<RenameDialog, string>(RenameDialog, {
  header: 'Rename project',
  width: '32rem',
  data: { name },
});
ref.closed.subscribe((newName) => newName && this.rename(newName));
// in RenameDialog: data = inject(HX_DIALOG_DATA) as { name: string }; ref = inject(HxDialogRef); this.ref.close(name)
```

## Confirmation

```ts
private readonly confirmation = inject(HxConfirmationService);

async remove(project: Project): Promise<void> {
  const accepted = await this.confirmation.confirmAsync({
    header: 'Delete project',
    message: `Delete "${project.name}"?`,
    acceptLabel: 'Delete',
    rejectLabel: 'Cancel',
    acceptSeverity: 'danger',
  });
  if (accepted) this.delete(project);
}
```

Root component, once: `<hx-confirm-dialog />` (`HxConfirmDialog` in `imports`). For a question at the button, pass `target: event` and add `<hx-confirm-popup />`.

## Path field with picker

An input group is not a field control: label it yourself.

```html
<label for="folder">Folder</label>
<hx-input-group>
  <input hx-input id="folder" [formField]="form.folder" />
  <button hx-button type="button" variant="outlined" (click)="pickFolder()">Browse…</button>
</hx-input-group>
```

`imports`: `HxInputGroup`, `HxInput`, `HxButton`, `FormField`. The picker writes with `form.folder().value.set(path)`.

## List of rows

Rows instead of raw or text buttons:

```html
<hx-list aria-label="Projects">
  @for (project of projects(); track project.id) {
  <button
    hx-list-row
    type="button"
    [selected]="project.id === chosen()"
    (click)="chosen.set(project.id)"
  >
    <span class="hx-list-row-label">{{ project.name }}</span>
    <span class="hx-list-row-meta">{{ project.updated }}</span>
  </button>
  }
</hx-list>
```

`imports`: `HxList`, `HxListRow`. A row holds no other button, link or field. Navigation: `a[hx-list-row]` with `routerLink` and `current`.
