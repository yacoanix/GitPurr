import type { MenuItem } from "#lib/components/common/menu.ts";
import { t } from "#lib/i18n/index.ts";
import { shortcutHint } from "#lib/stores/shortcuts.ts";
import type { FileStatus } from "#lib/api/diff.ts";
import type { SubmoduleState } from "#lib/api/submodule.ts";
import { ignoreOptions } from "./ignore";
import type { WebHost } from "./remoteurl";
import { branchOnRemote } from "#lib/stores/pullrequests.ts";

const HOST_LABELS: Record<WebHost, string> = {
  github: "GitHub",
  gitlab: "GitLab",
  bitbucket: "Bitbucket",
};

/** What was right-clicked. */
export type MenuTarget =
  | {
      type: "commit";
      sha: string;
      summary: string;
      isStash: boolean;
      /** The commit has several parents: it cannot be rewritten with the quick actions. */
      isMerge?: boolean;
      /** Commit that was selected before this one was right-clicked, to compare against. */
      compareBase?: string | null;
    }
  /** A file of a commit (`sha`) or of the working tree (`sha` is `null`). */
  | {
      type: "file";
      filePath: string;
      status: FileStatus;
      sha: string | null;
      /** An untracked working tree file: the ignore entries are offered. */
      untracked?: boolean;
    }
  | {
      type: "local";
      name: string;
      isCurrent: boolean;
      /** Remote branch it tracks or is paired with (`origin/main`), if any. */
      remoteRef: string | null;
    }
  | { type: "remote"; fullName: string; remote: string; name: string }
  | { type: "tag"; name: string }
  /** The header of the local branches section. */
  | { type: "locals" }
  /** The header of the Tags section. */
  | { type: "tags" }
  | { type: "stash"; index: number; message: string }
  | { type: "submodule"; path: string; state: SubmoduleState; absPath: string }
  | {
      type: "worktree";
      path: string;
      isMain: boolean;
      isCurrent: boolean;
      locked: boolean;
      prunable: boolean;
    }
  /** The header of the Worktrees section. */
  | { type: "worktrees" }
  /** A configured remote (sidebar header of a remote). */
  | { type: "remoteRepo"; name: string; url: string };

export interface MenuContext {
  /** Checked-out branch, `null` when HEAD is detached. */
  current: string | null;
  /** An operation is running or waiting to be finished: history-changing items are disabled. */
  locked: boolean;
  /** Known hosting service of the remote, to offer "Open on ...". */
  webHost?: WebHost | null;
  /** Pull requests of the hosting repository, when the repository has one. */
  pullRequests?: {
    /** Remote the hosting repository was found through. */
    remote: string;
    /** Translated "pull request" / "merge request". */
    noun: string;
    /** Number of the open pull request coming from `branch`. */
    existing: (branch: string) => number | null;
  } | null;
  /** Whether the graph currently shows the branch (local name or `origin/name`). */
  isVisible?: (kind: "local" | "remote", name: string) => boolean;
}

function commitMenu(target: Extract<MenuTarget, { type: "commit" }>, ctx: MenuContext): MenuItem[] {
  const copy: MenuItem[] = [
    { id: "copy-sha", label: t("menu.copySha"), separator: !target.isStash },
    { id: "copy-short-sha", label: t("menu.copyShortSha") },
    { id: "copy-message", label: t("menu.copyMessage") },
    ...(ctx.webHost && !target.isStash
      ? [{ id: "open-web", label: t("menu.openOn", { host: HOST_LABELS[ctx.webHost] }) }]
      : []),
  ];
  if (target.isStash) return copy.map((item) => ({ ...item, separator: false }));
  const off = ctx.locked;
  const compare: MenuItem[] =
    target.compareBase && target.compareBase !== target.sha
      ? [
          {
            id: "compare",
            label: t("menu.compareWithSelected", { sha: target.compareBase.slice(0, 7) }),
            separator: true,
          },
        ]
      : [];
  // History editing needs a checked-out branch; merge commits only allow the full editor.
  const noBranch = off || ctx.current === null;
  const rewrite: MenuItem[] = [
    {
      id: "rebase-interactive",
      label: t("menu.rebaseInteractive"),
      disabled: noBranch,
      separator: true,
    },
    {
      id: "rewrite",
      label: t("menu.rewrite"),
      disabled: noBranch || !!target.isMerge,
      children: [
        { id: "rewrite-reword", label: t("menu.rewrite.reword") },
        { id: "rewrite-squash", label: t("menu.rewrite.squash") },
        { id: "rewrite-move-up", label: t("menu.rewrite.moveUp") },
        { id: "rewrite-move-down", label: t("menu.rewrite.moveDown") },
        { id: "rewrite-drop", label: t("menu.rewrite.drop"), danger: true, separator: true },
      ],
    },
  ];
  return [
    { id: "checkout-commit", label: t("menu.checkoutCommit"), disabled: off },
    { id: "create-branch", label: t("menu.createBranchHere"), disabled: off },
    { id: "create-tag", label: t("menu.createTagHere"), disabled: off },
    { id: "cherry-pick", label: t("menu.cherryPick"), disabled: off, separator: true },
    { id: "revert", label: t("menu.revert"), disabled: off },
    {
      id: "reset",
      label: t("menu.reset"),
      disabled: off,
      children: [
        { id: "reset-soft", label: t("menu.reset.soft") },
        { id: "reset-mixed", label: t("menu.reset.mixed") },
        { id: "reset-hard", label: t("menu.reset.hard"), danger: true },
      ],
    },
    ...rewrite,
    ...compare,
    ...copy,
  ];
}

function fileMenu(target: Extract<MenuTarget, { type: "file" }>): MenuItem[] {
  // A file that is not in the commit (or at HEAD) cannot be blamed.
  const noBlame = target.status === "deleted" || (target.sha === null && target.status === "added");
  const ignore: MenuItem[] = [];
  if (target.untracked) {
    const options = ignoreOptions(target.filePath);
    ignore.push(
      { id: "ignore-file", label: t("menu.ignoreFile"), separator: true },
      {
        id: "ignore-extension",
        label: options.extension
          ? t("menu.ignoreExtension", { ext: options.extension })
          : t("menu.ignoreExtension.none"),
        disabled: !options.extension,
      },
      {
        id: "ignore-folder",
        label: options.folder
          ? t("menu.ignoreFolder", { folder: options.folder })
          : t("menu.ignoreFolder.none"),
        disabled: !options.folder,
      },
    );
  }
  return [
    { id: "history", label: t("menu.fileHistory"), disabled: !!target.untracked },
    { id: "blame", label: t("menu.fileBlame"), disabled: noBlame || !!target.untracked },
    ...ignore,
    { id: "copy-path", label: t("menu.copyPath"), separator: true },
  ];
}

/** Merge / rebase entries relative to the current branch; `ref` is the other side. */
function integrate(ref: string, ctx: MenuContext, same: boolean): MenuItem[] {
  const unavailable = ctx.locked || ctx.current === null || same;
  const current = ctx.current ?? "HEAD";
  return [
    {
      id: "merge",
      label: t("menu.mergeInto", { name: ref, current }),
      disabled: unavailable,
      separator: true,
    },
    {
      id: "rebase",
      label: t("menu.rebaseOnto", { current, name: ref }),
      disabled: unavailable,
    },
  ];
}

/** Show/hide and "show only" entries of a branch. */
function visibilityItems(ctx: MenuContext, kind: "local" | "remote", name: string): MenuItem[] {
  const shown = ctx.isVisible?.(kind, name) ?? true;
  return [
    {
      id: "toggle-visible",
      label: shown ? t("menu.hideBranch") : t("menu.showBranch"),
      separator: true,
    },
    { id: "solo", label: t("menu.showOnlyBranch") },
  ];
}

/** Create / open pull request of a branch that tracks a branch of the hosting remote. */
function pullRequestItems(
  target: Extract<MenuTarget, { type: "local" }>,
  ctx: MenuContext,
): MenuItem[] {
  const prs = ctx.pullRequests;
  if (!prs || !target.remoteRef || branchOnRemote(target.remoteRef, prs.remote) === null) {
    return [];
  }
  const number = prs.existing(target.name);
  return [
    number === null
      ? { id: "create-pr", label: t("menu.createPullRequest", { noun: prs.noun }), separator: true }
      : {
          id: "open-pr",
          label: t("menu.openPullRequest", { noun: prs.noun, number }),
          separator: true,
        },
  ];
}

function localMenu(target: Extract<MenuTarget, { type: "local" }>, ctx: MenuContext): MenuItem[] {
  const off = ctx.locked;
  const items: MenuItem[] = [
    { id: "checkout", label: t("menu.checkout"), disabled: off || target.isCurrent },
    ...integrate(target.name, ctx, target.isCurrent),
    {
      id: "push",
      label: t("menu.pushBranch", { name: target.name }),
      hint: shortcutHint("push"),
      disabled: off,
      separator: true,
    },
    ...(target.isCurrent
      ? [
          {
            id: "pull",
            label: t("menu.pullBranch", { name: target.name }),
            hint: shortcutHint("pull"),
            disabled: off,
          },
        ]
      : []),
    ...pullRequestItems(target, ctx),
    { id: "create-branch", label: t("menu.createBranchFrom"), disabled: off, separator: true },
    { id: "rename", label: t("menu.rename"), disabled: off },
    { id: "set-upstream", label: t("menu.setUpstream"), disabled: off },
    {
      id: "delete",
      label: t("menu.deleteBranch"),
      disabled: off || target.isCurrent,
      danger: true,
      separator: true,
    },
  ];
  if (target.remoteRef) {
    items.push({
      id: "delete-remote",
      label: t("menu.deleteRemoteBranch", { name: target.remoteRef }),
      disabled: off,
      danger: true,
    });
  }
  items.push(...visibilityItems(ctx, "local", target.name));
  items.push({ id: "copy-name", label: t("menu.copyName"), separator: true });
  return items;
}

function remoteMenu(target: Extract<MenuTarget, { type: "remote" }>, ctx: MenuContext): MenuItem[] {
  const off = ctx.locked;
  return [
    { id: "checkout", label: t("menu.checkoutTracking"), disabled: off },
    ...integrate(target.fullName, ctx, false),
    {
      id: "pull-merge",
      label: t("menu.pullInto", { name: target.fullName, current: ctx.current ?? "HEAD" }),
      disabled: off || ctx.current === null,
    },
    {
      id: "fetch-remote",
      label: t("menu.fetchRemote", { name: target.remote }),
      disabled: off,
    },
    { id: "create-branch", label: t("menu.createBranchFrom"), disabled: off, separator: true },
    {
      id: "delete-remote",
      label: t("menu.deleteRemoteBranch", { name: target.fullName }),
      disabled: off,
      danger: true,
      separator: true,
    },
    ...visibilityItems(ctx, "remote", target.fullName),
    { id: "copy-name", label: t("menu.copyName"), separator: true },
  ];
}

function tagMenu(ctx: MenuContext): MenuItem[] {
  const off = ctx.locked;
  return [
    { id: "checkout-tag", label: t("menu.checkoutTag"), disabled: off },
    { id: "push-tag", label: t("menu.pushTag"), disabled: off, separator: true },
    { id: "push-all-tags", label: t("menu.pushAllTags"), disabled: off },
    { id: "delete-tag", label: t("menu.deleteTag"), disabled: off, danger: true, separator: true },
    { id: "delete-remote-tag", label: t("menu.deleteRemoteTag"), disabled: off, danger: true },
    { id: "copy-name", label: t("menu.copyName"), separator: true },
  ];
}

function tagsMenu(ctx: MenuContext): MenuItem[] {
  return [{ id: "push-all-tags", label: t("menu.pushAllTags"), disabled: ctx.locked }];
}

function submoduleMenu(
  target: Extract<MenuTarget, { type: "submodule" }>,
  ctx: MenuContext,
): MenuItem[] {
  const off = ctx.locked;
  const uninitialized = target.state === "uninitialized";
  return [
    uninitialized
      ? { id: "init-update", label: t("menu.submoduleInit"), disabled: off }
      : { id: "update", label: t("menu.submoduleUpdate"), disabled: off },
    { id: "open", label: t("menu.submoduleOpen"), disabled: uninitialized },
    { id: "copy-path", label: t("menu.copyPath"), separator: true },
  ];
}

function worktreeMenu(
  target: Extract<MenuTarget, { type: "worktree" }>,
  ctx: MenuContext,
): MenuItem[] {
  const off = ctx.locked;
  const items: MenuItem[] = [
    { id: "open", label: t("menu.worktreeOpen"), disabled: target.isCurrent || target.prunable },
  ];
  if (!target.isMain) {
    items.push({
      id: "remove",
      label: t("menu.worktreeRemove"),
      disabled: off || target.isCurrent,
      danger: true,
      separator: true,
    });
  }
  items.push(
    { id: "prune", label: t("menu.worktreePrune"), disabled: off || !target.prunable },
    { id: "copy-path", label: t("menu.copyPath"), separator: true },
  );
  return items;
}

function worktreesMenu(ctx: MenuContext): MenuItem[] {
  return [
    { id: "add", label: t("menu.worktreeAdd"), disabled: ctx.locked },
    { id: "prune", label: t("menu.worktreePrune"), disabled: ctx.locked },
  ];
}

function localsMenu(ctx: MenuContext): MenuItem[] {
  return [{ id: "cleanup", label: t("menu.cleanupBranches"), disabled: ctx.locked }];
}

function stashMenu(ctx: MenuContext): MenuItem[] {
  const off = ctx.locked;
  return [
    { id: "apply", label: t("menu.stashApply"), disabled: off },
    { id: "pop", label: t("menu.stashPop"), disabled: off },
    { id: "create-branch", label: t("menu.stashBranch"), disabled: off },
    { id: "drop", label: t("menu.stashDrop"), disabled: off, danger: true, separator: true },
    { id: "copy-message", label: t("menu.copyMessage"), separator: true },
  ];
}

function remoteRepoMenu(ctx: MenuContext): MenuItem[] {
  const off = ctx.locked;
  return [
    { id: "fetch", label: t("menu.fetchThisRemote"), disabled: off },
    { id: "edit-url", label: t("menu.remoteEditUrl"), disabled: off, separator: true },
    { id: "rename", label: t("menu.remoteRename"), disabled: off },
    { id: "remove", label: t("menu.remoteRemove"), disabled: off, danger: true },
    { id: "copy-url", label: t("menu.copyUrl"), separator: true },
  ];
}

/** Builds the context menu entries for a right-clicked commit, branch, tag, stash or remote. */
export function buildMenu(target: MenuTarget, ctx: MenuContext): MenuItem[] {
  switch (target.type) {
    case "commit":
      return commitMenu(target, ctx);
    case "file":
      return fileMenu(target);
    case "local":
      return localMenu(target, ctx);
    case "remote":
      return remoteMenu(target, ctx);
    case "tag":
      return tagMenu(ctx);
    case "locals":
      return localsMenu(ctx);
    case "tags":
      return tagsMenu(ctx);
    case "stash":
      return stashMenu(ctx);
    case "submodule":
      return submoduleMenu(target, ctx);
    case "worktree":
      return worktreeMenu(target, ctx);
    case "worktrees":
      return worktreesMenu(ctx);
    case "remoteRepo":
      return remoteRepoMenu(ctx);
  }
}
