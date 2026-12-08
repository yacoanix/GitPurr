export default {
  extends: ["@commitlint/config-conventional"],
  rules: {
    "scope-enum": [
      2,
      "always",
      [
        "graph",
        "staging",
        "branches",
        "remotes",
        "stash",
        "diff",
        "ui",
        "core",
        "i18n",
        "theme",
        "release",
        "deps",
        "ci",
      ],
    ],
    "scope-empty": [0],
  },
};
