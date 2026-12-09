import { validateBranchName, validateTagName } from "$lib/api/ops";
import type { ValueValidator } from "$lib/components/common/validation";
import { dropMenu, type DragSource } from "$lib/components/graph/dnd";
import { buildMenu, type MenuContext, type MenuTarget } from "$lib/components/graph/menus";
import { t } from "$lib/i18n";
import { askConfirm, askPrompt } from "$lib/stores/dialogs.svelte";
import { openMenu, openMenuAt } from "$lib/stores/menu.svelte";
import { getRepoOps, notify } from "$lib/stores/ops.svelte";
import { repos } from "$lib/stores/repos.svelte";

function tab(path: string) {
  return repos.tabs.find((tb) => tb.id === path) ?? null;
}

/** Checked-out branch and lock state of a repository, for building menus. */
export function menuContext(path: string): MenuContext {
  return {
    current: tab(path)?.info.head ?? null,
    locked: getRepoOps(path).locked,
  };
}

/** Validates a branch name with git; `allowed` may already exist (renaming to itself). */
export function branchNameValidator(path: string, allowed?: string): ValueValidator {
  return async (value) => {
    const check = await validateBranchName(path, value);
    if (!check.valid) return t("prompt.invalidName");
    if (check.exists && value !== allowed) return t("prompt.branchExists", { name: value });
    return null;
  };
}

export function tagNameValidator(path: string): ValueValidator {
  return async (value) => {
    const check = await validateTagName(path, value);
    if (!check.valid) return t("prompt.invalidName");
    if (check.exists) return t("prompt.tagExists", { name: value });
    return null;
  };
}

async function copy(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    notify(t("menu.copied"));
  } catch {
    // Clipboard unavailable: nothing to do.
  }
}

/** Asks for a branch name and creates it at `startPoint` (checking it out). */
export async function promptCreateBranch(path: string, startPoint: string): Promise<void> {
  const result = await askPrompt({
    title: t("prompt.createBranch.title"),
    label: t("prompt.branchName"),
    confirmLabel: t("prompt.createBranch.confirm"),
    placeholder: "feature/my-branch",
    validate: branchNameValidator(path),
  });
  if (result) await getRepoOps(path).createBranch(result.value.trim(), startPoint, true);
}

function remoteParts(fullName: string): { remote: string; name: string } {
  const slash = fullName.indexOf("/");
  return { remote: fullName.slice(0, slash), name: fullName.slice(slash + 1) };
}

async function confirmDeleteRemote(path: string, fullName: string): Promise<void> {
  const ok = await askConfirm({
    title: t("confirm.deleteRemote.title"),
    message: t("confirm.deleteRemote.message", { name: fullName }),
    confirmLabel: t("confirm.deleteRemote.confirm"),
    danger: true,
  });
  if (!ok) return;
  const { remote, name } = remoteParts(fullName);
  await getRepoOps(path).deleteRemoteBranch(remote, name);
}

/** Executes the context menu entry `id` chosen for `target`. */
export async function runMenuAction(path: string, target: MenuTarget, id: string): Promise<void> {
  const ops = getRepoOps(path);
  switch (target.type) {
    case "commit":
      return commitAction(path, target, id);
    case "tag":
      if (id === "copy-name") return copy(target.name);
      if (id === "delete-tag") {
        const ok = await askConfirm({
          title: t("confirm.deleteTag.title"),
          message: t("confirm.deleteTag.message", { name: target.name }),
          confirmLabel: t("confirm.deleteTag.confirm"),
          danger: true,
        });
        if (ok) await ops.deleteTag(target.name);
      }
      return;
    case "remote":
      switch (id) {
        case "checkout":
          await ops.checkoutRemote(target.fullName);
          return;
        case "merge":
          await ops.merge(target.fullName);
          return;
        case "rebase":
          await ops.rebase(target.fullName);
          return;
        case "create-branch":
          return promptCreateBranch(path, target.fullName);
        case "delete-remote":
          return confirmDeleteRemote(path, target.fullName);
        case "copy-name":
          return copy(target.fullName);
      }
      return;
    case "local":
      return localAction(path, target, id);
  }
}

async function commitAction(
  path: string,
  target: Extract<MenuTarget, { type: "commit" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "checkout-commit":
      await ops.checkoutCommit(target.sha);
      return;
    case "create-branch":
      return promptCreateBranch(path, target.sha);
    case "create-tag": {
      const result = await askPrompt({
        title: t("prompt.createTag.title"),
        label: t("prompt.tagName"),
        confirmLabel: t("prompt.createTag.confirm"),
        placeholder: "v1.0.0",
        secondaryLabel: t("prompt.tagMessage"),
        validate: tagNameValidator(path),
      });
      if (result) {
        await ops.createTag(result.value.trim(), target.sha, result.secondary.trim() || undefined);
      }
      return;
    }
    case "cherry-pick":
      await ops.cherryPick(target.sha);
      return;
    case "revert":
      await ops.revert(target.sha);
      return;
    case "reset-soft":
      await ops.reset(target.sha, "soft");
      return;
    case "reset-mixed":
      await ops.reset(target.sha, "mixed");
      return;
    case "reset-hard": {
      const ok = await askConfirm({
        title: t("confirm.resetHard.title"),
        message: t("confirm.resetHard.message", { sha: target.sha.slice(0, 7) }),
        confirmLabel: t("confirm.resetHard.confirm"),
        danger: true,
      });
      if (ok) await ops.reset(target.sha, "hard");
      return;
    }
    case "copy-sha":
      return copy(target.sha);
    case "copy-message":
      return copy(target.summary);
  }
}

async function localAction(
  path: string,
  target: Extract<MenuTarget, { type: "local" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "checkout":
      await ops.checkout(target.name);
      return;
    case "merge":
      await ops.merge(target.name);
      return;
    case "rebase":
      await ops.rebase(target.name);
      return;
    case "create-branch":
      return promptCreateBranch(path, target.name);
    case "rename": {
      const result = await askPrompt({
        title: t("prompt.rename.title"),
        label: t("prompt.branchName"),
        confirmLabel: t("prompt.rename.confirm"),
        initial: target.name,
        validate: branchNameValidator(path, target.name),
      });
      const name = result?.value.trim();
      if (name && name !== target.name) await ops.renameBranch(target.name, name);
      return;
    }
    case "set-upstream": {
      const options = (tab(path)?.refs?.remotes ?? []).map((r) => r.fullName);
      if (options.length === 0) {
        notify(t("prompt.noRemotes"));
        return;
      }
      const result = await askPrompt({
        title: t("prompt.upstream.title", { name: target.name }),
        label: t("prompt.upstream.label"),
        confirmLabel: t("prompt.upstream.confirm"),
        initial: target.remoteRef ?? undefined,
        options,
      });
      if (result?.value) await ops.setUpstream(target.name, result.value);
      return;
    }
    case "delete":
      await ops.deleteBranch(target.name);
      return;
    case "delete-remote":
      if (target.remoteRef) return confirmDeleteRemote(path, target.remoteRef);
      return;
    case "copy-name":
      return copy(target.name);
  }
}

/** Right-click handler: opens the context menu of `target` at the pointer. */
export function showContextMenu(event: MouseEvent, path: string, target: MenuTarget): void {
  openMenuAt(event, buildMenu(target, menuContext(path)), (id) => {
    void runMenuAction(path, target, id);
  });
}

/** Shows the merge / rebase popup after `source` was dropped on `target`. */
export function showDropMenu(
  path: string,
  source: DragSource,
  target: string,
  x: number,
  y: number,
): void {
  const ctx = menuContext(path);
  const { items, plans } = dropMenu(source, target, ctx.current);
  const locked = ctx.locked;
  openMenu(
    x,
    y,
    items.map((item) => ({ ...item, disabled: locked })),
    (id) => {
      const plan = plans[id];
      if (plan) void getRepoOps(path).execute(plan);
    },
  );
}

/** Branch button of the toolbar: new branch from HEAD. */
export function createBranchFromHead(path: string): Promise<void> {
  return promptCreateBranch(path, "HEAD");
}
