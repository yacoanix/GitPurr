import type { FileChange } from "$lib/api/diff";

export interface DirNode {
  type: "dir";
  name: string;
  /** Full path of the directory (compressed chains join with `/`). */
  path: string;
  children: TreeNode[];
}

export interface FileNode {
  type: "file";
  name: string;
  path: string;
  file: FileChange;
}

export type TreeNode = DirNode | FileNode;

export interface TreeRow {
  node: TreeNode;
  depth: number;
}

/** Splits a path into its directory (with trailing slash) and file name. */
export function splitPath(path: string): { dir: string; name: string } {
  const i = path.lastIndexOf("/");
  return i < 0 ? { dir: "", name: path } : { dir: path.slice(0, i + 1), name: path.slice(i + 1) };
}

function sortNodes(nodes: TreeNode[]): void {
  nodes.sort((a, b) =>
    a.type !== b.type ? (a.type === "dir" ? -1 : 1) : a.name.localeCompare(b.name),
  );
  for (const n of nodes) if (n.type === "dir") sortNodes(n.children);
}

/** Merges directories that only contain another directory ("a" > "b" becomes "a/b"). */
function compress(node: DirNode): DirNode {
  let current = node;
  while (current.children.length === 1 && current.children[0].type === "dir") {
    const child: DirNode = current.children[0];
    current = {
      type: "dir",
      name: `${current.name}/${child.name}`,
      path: child.path,
      children: child.children,
    };
  }
  current.children = current.children.map((c) => (c.type === "dir" ? compress(c) : c));
  return current;
}

/** Builds a sorted tree (directories first) from the changed files. */
export function buildTree(files: FileChange[]): TreeNode[] {
  const root: DirNode = { type: "dir", name: "", path: "", children: [] };
  for (const file of files) {
    const parts = file.path.split("/");
    let dir = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const path = parts.slice(0, i + 1).join("/");
      let next = dir.children.find((c): c is DirNode => c.type === "dir" && c.path === path);
      if (!next) {
        next = { type: "dir", name: parts[i], path, children: [] };
        dir.children.push(next);
      }
      dir = next;
    }
    dir.children.push({ type: "file", name: parts[parts.length - 1], path: file.path, file });
  }
  sortNodes(root.children);
  return root.children.map((c) => (c.type === "dir" ? compress(c) : c));
}

/** Depth-first visible rows, skipping children of collapsed directories. */
export function flattenTree(nodes: TreeNode[], collapsed: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (list: TreeNode[], depth: number) => {
    for (const node of list) {
      rows.push({ node, depth });
      if (node.type === "dir" && !collapsed.has(node.path)) walk(node.children, depth + 1);
    }
  };
  walk(nodes, 0);
  return rows;
}
