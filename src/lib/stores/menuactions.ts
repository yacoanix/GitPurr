import { openExternal, openInTerminal, revealInExplorer } from "#lib/api/system.ts";
import { commitWebLink, preferredRemoteUrl, repoWebLink } from "#lib/components/graph/remoteurl.ts";
import { prefs } from "#lib/stores/prefs.svelte.ts";
import { errorMessage } from "#lib/api/repo.ts";
import { validateBranchName, validateTagName } from "#lib/api/ops.ts";
import type { ValueValidator } from "#lib/components/common/validation.ts";
import { dropMenu, type DragSource } from "#lib/components/graph/dnd.ts";
import { buildMenu, type MenuContext, type MenuTarget } from "#lib/components/graph/menus.ts";
import { t } from "#lib/i18n/index.ts";
import { freeBranches } from "#lib/components/common/worktree.ts";
import { openCleanup } from "#lib/stores/cleanup.svelte.ts";
import { askChoice, askConfirm, askPrompt, askWorktree } from "#lib/stores/dialogs.svelte.ts";
import { getExtras } from "#lib/stores/extras.svelte.ts";
import { openMenu, openMenuAt } from "#lib/stores/menu.svelte.ts";
import { fetchAll, pullCurrent, pullRemoteBranch, pushBranch } from "#lib/stores/network.svelte.ts";
import { getRepoOps, notify, warn } from "#lib/stores/ops.svelte.ts";
import { openRepo, repos } from "#lib/stores/repos.svelte.ts";
import { compareWithSelected } from "#lib/stores/compare.ts";
import { getHistory } from "#lib/stores/history.svelte.ts";
import { getFilter } from "#lib/stores/graphfilter.svelte.ts";
import { isRefVisible, localKey, remoteKey } from "#lib/stores/graphfilter.ts";
import { showOnly, toggleBranch } from "#lib/stores/graphfilteractions.ts";
import { openRebaseEditor, runQuickRewrite } from "#lib/stores/rewrite.ts";
import { openCreatePr, openPrDetail } from "#lib/stores/prdialogs.svelte.ts";
import { openPublish } from "#lib/stores/repodialogs.svelte.ts";
import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
import { nounKey } from "#lib/stores/pullrequests.ts";

function tab(path: string) {
  return repos.tabs.find((tb) => tb.id === path) ?? null;
}

/** Checked-out branch and lock state of a repository, for building menus. */
export function menuContext(path: string): MenuContext {
  return {
    current: tab(path)?.info.head ?? null,
    locked: getRepoOps(path).locked,
    webHost: repoWebHost(path),
    pullRequests: pullRequestMenu(path),
    isVisible: (kind, name) => {
      const head = tab(path)?.info.head;
      return isRefVisible(
        getFilter(path),
        kind === "local" ? localKey(name) : remoteKey(name),
        head ? localKey(head) : null,
      );
    },
  };
}

/** Hosting data for the pull request entries of the branch menu; `null` without hosting. */
function pullRequestMenu(path: string): MenuContext["pullRequests"] {
  const store = getPullRequests(path);
  const hosting = store.hosting;
  if (!hosting) return null;
  return {
    remote: hosting.remote,
    noun: t(nounKey(hosting.provider)),
    existing: (branch) => store.bySource.get(branch)?.number ?? null,
  };
}

function originUrl(path: string): string | null {
  return preferredRemoteUrl(tab(path)?.remotes ?? []);
}

/** Known hosting service of the repository's remote, for the "Open on ..." entry. */
function repoWebHost(path: string) {
  const url = originUrl(path);
  return url ? (repoWebLink(url)?.host ?? null) : null;
}

/** Context menu entries of a repository tab or the sidebar header. */
export async function runRepoAction(path: string, id: string): Promise<void> {
  try {
    if (id === "reveal") await revealInExplorer(path);
    else if (id === "terminal") await openInTerminal(path);
    else if (id === "copy-path") await copy(path);
  } catch (e) {
    warn(errorMessage(e));
  }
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

/**
 * Asks for a tag name and an optional message (which makes the tag annotated) and creates it
 * at `target` (a commit; HEAD by default).
 */
export async function promptCreateTag(path: string, target = "HEAD"): Promise<void> {
  const result = await askPrompt({
    title: t("prompt.createTag.title"),
    label: t("prompt.tagName"),
    confirmLabel: t("prompt.createTag.confirm"),
    placeholder: "v1.0.0",
    hint: t("prompt.createTag.hint"),
    secondaryLabel: t("prompt.tagMessage"),
    validate: tagNameValidator(path),
  });
  if (result) {
    await getRepoOps(path).createTag(
      result.value.trim(),
      target,
      result.secondary.trim() || undefined,
    );
  }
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
  if (id === "toggle-visible" || id === "solo") {
    if (target.type === "local" || target.type === "remote") {
      const key = target.type === "local" ? localKey(target.name) : remoteKey(target.fullName);
      const refs = tab(path)?.refs ?? null;
      const head = tab(path)?.info.head;
      if (id === "solo") showOnly(path, key, refs);
      else toggleBranch(path, key, refs, head ? localKey(head) : null);
    }
    return;
  }
  switch (target.type) {
    case "commit":
      return commitAction(path, target, id);
    case "file":
      return fileAction(path, target, id);
    case "tag":
      return tagAction(path, target.name, id);
    case "locals":
      if (id === "cleanup") openCleanup(path);
      return;
    case "tags":
      if (id === "push-all-tags") await ops.pushAllTags();
      return;
    case "submodule":
      return submoduleAction(path, target, id);
    case "worktree":
      return worktreeAction(path, target, id);
    case "worktrees":
      if (id === "add") return promptAddWorktree(path);
      if (id === "prune") await ops.pruneWorktrees();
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
        case "pull-merge":
          await pullRemoteBranch(path, target.remote, target.fullName);
          return;
        case "fetch-remote":
          await fetchAll(path, { remote: target.remote });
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
    case "stash":
      return stashAction(path, target, id);
    case "remoteRepo":
      return remoteRepoAction(path, target, id);
  }
}

async function tagAction(path: string, name: string, id: string): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "checkout-tag": {
      const ok = await askConfirm({
        title: t("confirm.checkoutTag.title"),
        message: t("confirm.checkoutTag.message", { name }),
        confirmLabel: t("confirm.checkoutTag.confirm"),
      });
      if (ok) await ops.checkoutTag(name);
      return;
    }
    case "push-tag":
      await ops.pushTag(name);
      return;
    case "push-all-tags":
      await ops.pushAllTags();
      return;
    case "delete-tag": {
      const ok = await askConfirm({
        title: t("confirm.deleteTag.title"),
        message: t("confirm.deleteTag.message", { name }),
        confirmLabel: t("confirm.deleteTag.confirm"),
        danger: true,
      });
      if (ok) await ops.deleteTag(name);
      return;
    }
    case "delete-remote-tag": {
      const ok = await askConfirm({
        title: t("confirm.deleteRemoteTag.title"),
        message: t("confirm.deleteRemoteTag.message", { name }),
        confirmLabel: t("confirm.deleteRemoteTag.confirm"),
        danger: true,
      });
      if (ok) await ops.deleteRemoteTag(name);
      return;
    }
    case "copy-name":
      return copy(name);
  }
}

async function submoduleAction(
  path: string,
  target: Extract<MenuTarget, { type: "submodule" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "init-update":
      await ops.initUpdateSubmodule(target.path);
      return;
    case "update":
      await ops.updateSubmodule(target.path);
      return;
    case "open":
      await openRepo(target.absPath);
      return;
    case "copy-path":
      return copy(target.path);
  }
}

async function worktreeAction(
  path: string,
  target: Extract<MenuTarget, { type: "worktree" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "open":
      await openRepo(target.path);
      return;
    case "remove": {
      const choice = await askChoice({
        title: t("confirm.removeWorktree.title"),
        message: t("confirm.removeWorktree.message", { path: target.path }),
        choices: [
          { id: "remove", label: t("confirm.removeWorktree.confirm"), danger: true },
          { id: "force", label: t("confirm.removeWorktree.force"), danger: true },
        ],
      });
      if (choice === "remove" || choice === "force") {
        await ops.removeWorktree(target.path, choice === "force");
      }
      return;
    }
    case "prune":
      await ops.pruneWorktrees();
      return;
    case "copy-path":
      return copy(target.path);
  }
}

/** Sidebar "+" of the Worktrees section: asks for a folder and a branch. */
export async function promptAddWorktree(path: string): Promise<void> {
  const local = (tab(path)?.refs?.local ?? []).map((b) => b.name);
  const result = await askWorktree({
    branches: freeBranches(local, getExtras(path).worktrees),
    validate: branchNameValidator(path),
    repoPath: path,
  });
  if (result) await getRepoOps(path).addWorktree(result.dir, result.branch);
}

async function stashAction(
  path: string,
  target: Extract<MenuTarget, { type: "stash" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "apply":
      await ops.stashApply(target.index);
      return;
    case "pop":
      await ops.stashPop(target.index);
      return;
    case "drop": {
      const ok = await askConfirm({
        title: t("confirm.dropStash.title"),
        message: t("confirm.dropStash.message", { message: target.message }),
        confirmLabel: t("confirm.dropStash.confirm"),
        danger: true,
      });
      if (ok) await ops.stashDrop(target.index);
      return;
    }
    case "create-branch": {
      const result = await askPrompt({
        title: t("prompt.stashBranch.title"),
        label: t("prompt.branchName"),
        confirmLabel: t("prompt.stashBranch.confirm"),
        placeholder: "feature/my-branch",
        validate: branchNameValidator(path),
      });
      if (result) await ops.stashBranch(target.index, result.value.trim());
      return;
    }
    case "copy-message":
      return copy(target.message);
  }
}

async function remoteRepoAction(
  path: string,
  target: Extract<MenuTarget, { type: "remoteRepo" }>,
  id: string,
): Promise<void> {
  const ops = getRepoOps(path);
  switch (id) {
    case "fetch":
      await fetchAll(path, { remote: target.name });
      return;
    case "edit-url": {
      const result = await askPrompt({
        title: t("prompt.remoteUrl.title", { name: target.name }),
        label: t("prompt.remoteUrl"),
        confirmLabel: t("prompt.remoteUrl.confirm"),
        initial: target.url,
      });
      const url = result?.value.trim();
      if (url && url !== target.url) await ops.setRemoteUrl(target.name, url);
      return;
    }
    case "rename": {
      const result = await askPrompt({
        title: t("prompt.remoteRename.title", { name: target.name }),
        label: t("prompt.remoteName"),
        confirmLabel: t("prompt.rename.confirm"),
        initial: target.name,
      });
      const name = result?.value.trim();
      if (name && name !== target.name) await ops.renameRemote(target.name, name);
      return;
    }
    case "remove": {
      const ok = await askConfirm({
        title: t("confirm.removeRemote.title"),
        message: t("confirm.removeRemote.message", { name: target.name }),
        confirmLabel: t("confirm.removeRemote.confirm"),
        danger: true,
      });
      if (ok) await ops.removeRemote(target.name);
      return;
    }
    case "copy-url":
      return copy(target.url);
  }
}

/** Sidebar "+" of the Remotes section: asks for a name and a URL. */
export async function promptAddRemote(path: string): Promise<void> {
  const result = await askPrompt({
    title: t("prompt.addRemote.title"),
    label: t("prompt.remoteName"),
    placeholder: "origin",
    confirmLabel: t("prompt.addRemote.confirm"),
    secondaryLabel: t("prompt.remoteUrl"),
    secondarySingleLine: true,
    secondaryRequired: true,
  });
  if (result) await getRepoOps(path).addRemote(result.value.trim(), result.secondary.trim());
}

/** What the stash dialog offers; `stagedOnly` excludes the other two. */
export interface StashOptions {
  includeUntracked: boolean;
  keepIndex: boolean;
  stagedOnly?: boolean;
}

/** Stash options from the dialog's toggles. */
export function stashOptionsFrom(toggles: Record<string, boolean> | undefined): StashOptions {
  return {
    includeUntracked: !!toggles?.untracked,
    keepIndex: !!toggles?.keepIndex,
    stagedOnly: !!toggles?.staged,
  };
}

/** Asks for an optional message and the stash options, then stashes the working changes. */
export async function promptStash(path: string, initial: StashOptions): Promise<void> {
  const result = await askPrompt({
    title: t("prompt.stash.title"),
    label: t("prompt.stash.message"),
    placeholder: t("prompt.stash.placeholder"),
    confirmLabel: t("prompt.stash.confirm"),
    allowEmpty: true,
    toggles: [
      {
        id: "untracked",
        label: t("prompt.stash.untracked"),
        initial: initial.includeUntracked,
        excludes: ["staged"],
      },
      {
        id: "keepIndex",
        label: t("prompt.stash.keepIndex"),
        initial: initial.keepIndex,
        excludes: ["staged"],
      },
      {
        id: "staged",
        label: t("prompt.stash.staged"),
        initial: initial.stagedOnly ?? false,
        excludes: ["untracked", "keepIndex"],
      },
    ],
  });
  if (!result) return;
  const message = result.value.trim();
  const options = stashOptionsFrom(result.toggles);
  await getRepoOps(path).stashSave(
    message || null,
    options.includeUntracked,
    options.keepIndex,
    options.stagedOnly,
  );
}

/** Toolbar button or dropdown entry `id` pressed for repository `path`. */
export async function runToolbarAction(path: string, id: string): Promise<void> {
  const ops = getRepoOps(path);
  if (id.startsWith("fetch-remote:")) {
    await fetchAll(path, { remote: id.slice("fetch-remote:".length) });
    return;
  }
  switch (id) {
    case "fetch-all":
      await fetchAll(path);
      return;
    case "fetch-prune":
      await fetchAll(path, { prune: true });
      return;
    case "pull":
      await pullCurrent(path);
      return;
    case "pull-ff-only":
      await pullCurrent(path, "ff-only");
      return;
    case "pull-merge":
      await pullCurrent(path, "merge");
      return;
    case "pull-rebase":
      await pullCurrent(path, "rebase");
      return;
    case "push": {
      // Nothing to push to yet: offer to create the remote repository on an account.
      const current = tab(path);
      if (current?.refs && current.remotes.length === 0) {
        openPublish(path, current.info.name);
        return;
      }
      await pushBranch(path);
      return;
    }
    case "push-upstream":
      await pushBranch(path, { setUpstream: true });
      return;
    case "push-force": {
      const ok = await askConfirm({
        title: t("net.force.title"),
        message: t("net.force.message", { branch: tab(path)?.info.head ?? "HEAD" }),
        confirmLabel: t("net.force.confirm"),
        danger: true,
      });
      if (ok) await pushBranch(path, { force: "withLease" });
      return;
    }
    case "stash":
      return promptStash(path, { includeUntracked: false, keepIndex: false });
    case "stash-untracked":
      return promptStash(path, { includeUntracked: true, keepIndex: false });
    case "stash-keep-index":
      return promptStash(path, { includeUntracked: false, keepIndex: true });
    case "stash-staged":
      return promptStash(path, { includeUntracked: false, keepIndex: false, stagedOnly: true });
    case "pop":
      await ops.stashPop(0);
      return;
    case "undo":
      await ops.undo();
      return;
    case "redo":
      await ops.redo();
      return;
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
    case "create-tag":
      return promptCreateTag(path, target.sha);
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
      const ok =
        !prefs.confirmDestructive ||
        (await askConfirm({
          title: t("confirm.resetHard.title"),
          message: t("confirm.resetHard.message", { sha: target.sha.slice(0, 7) }),
          confirmLabel: t("confirm.resetHard.confirm"),
          danger: true,
        }));
      if (ok) await ops.reset(target.sha, "hard");
      return;
    }
    case "rebase-interactive":
      return openRebaseEditor(path, target.sha);
    case "rewrite-reword":
      return runQuickRewrite(path, target.sha, "reword");
    case "rewrite-squash":
      return runQuickRewrite(path, target.sha, "squash-into-parent");
    case "rewrite-drop":
      return runQuickRewrite(path, target.sha, "drop");
    case "rewrite-move-up":
      return runQuickRewrite(path, target.sha, "move-up");
    case "rewrite-move-down":
      return runQuickRewrite(path, target.sha, "move-down");
    case "copy-sha":
      return copy(target.sha);
    case "copy-short-sha":
      return copy(target.sha.slice(0, 7));
    case "open-web": {
      const url = originUrl(path);
      const link = url ? commitWebLink(url, target.sha) : null;
      if (!link) return;
      try {
        await openExternal(link.url);
      } catch (e) {
        warn(errorMessage(e));
      }
      return;
    }
    case "compare":
      if (target.compareBase) await compareWithSelected(path, target.compareBase, target.sha);
      return;
    case "copy-message":
      return copy(target.summary);
  }
}

function fileAction(
  path: string,
  target: Extract<MenuTarget, { type: "file" }>,
  id: string,
): Promise<void> | void {
  switch (id) {
    case "history":
      return void getHistory(path).openHistory(target.filePath, target.sha);
    case "blame":
      return void getHistory(path).openBlame(target.filePath, target.sha);
    case "ignore-file":
      return void getRepoOps(path).ignore("file", target.filePath);
    case "ignore-extension":
      return void getRepoOps(path).ignore("extension", target.filePath);
    case "ignore-folder":
      return void getRepoOps(path).ignore("folder", target.filePath);
    case "copy-path":
      return copy(target.filePath);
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
    case "push":
      await pushBranch(path, { branch: target.name });
      return;
    case "pull":
      await pullCurrent(path);
      return;
    case "create-pr":
      openCreatePr(path, target.name);
      return;
    case "open-pr": {
      const pr = getPullRequests(path).bySource.get(target.name);
      if (pr) openPrDetail(path, pr);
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
export function showContextMenu(event: MouseEvent, path: string, raw: MenuTarget): void {
  const target = resolveTarget(path, raw);
  openMenuAt(event, buildMenu(target, menuContext(path)), (id) => {
    void runMenuAction(path, target, id);
  });
}

/**
 * A stash commit in the graph is a plain commit target until its stash index is looked up;
 * stash targets get their message filled in from the refs.
 */
export function resolveTarget(path: string, target: MenuTarget): MenuTarget {
  const stashes = tab(path)?.refs?.stashes ?? [];
  if (target.type === "commit" && target.isStash) {
    const stash = stashes.find((s) => s.sha === target.sha);
    return stash ? { type: "stash", index: stash.index, message: stash.message } : target;
  }
  if (target.type === "stash" && target.message === "") {
    const stash = stashes.find((s) => s.index === target.index);
    return stash ? { ...target, message: stash.message } : target;
  }
  return target;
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
