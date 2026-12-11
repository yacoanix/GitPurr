# Security policy

## Supported versions

Only the latest release receives security fixes. While GitPurr is below 1.0, betas count as releases. Older versions get no fixes; please update first.

## Reporting a vulnerability

Report privately through GitHub: open the [Security tab](https://github.com/yacoanix/GitPurr/security), choose **Advisories**, then **Report a vulnerability**.

Do not open public issues, pull requests or discussions for security problems.

Please include:

- GitPurr version and operating system.
- Steps to reproduce.
- The impact you expect (what an attacker could do).

## What to expect

GitPurr is maintained on a best-effort basis. You will get an acknowledgement as soon as possible, and fixes ship in the next release. There is no bounty program. If you want credit, say so and you will be named in the advisory.

## Scope notes

- Stored provider tokens live in the OS keychain, not in plain files.
- Updates are verified with minisign signatures.
- Windows installers are not Authenticode-signed. SmartScreen warnings are known and are not a vulnerability by themselves.
