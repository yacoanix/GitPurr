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
    // Squash-merge bodies list PR bullets that are often long; keep header limits only.
    "body-max-line-length": [0],
    "footer-max-line-length": [0],
  },
};
