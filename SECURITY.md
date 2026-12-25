# SeedBench security policy

This developer alpha runs firmware through local tools with your user account's permissions. Emulation provides no hardened security boundary. Use trusted firmware, projects, reports and traces. Keep system protections enabled. The project has no long-term support or guaranteed response schedule.

## Report a vulnerability privately

The planned reporting route is GitHub private vulnerability reporting for `aycow/seedbench`. When enabled, open the repository's **Security and quality** tab and choose **Report a vulnerability**. [GitHub's reporting guide](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/report-privately) explains the form.

If the option is unavailable, keep the finding private. You may open a general issue asking the maintainer to confirm a confidential contact method. Omit the affected component, impact, reproduction steps and attachments from that public request. Wait for a verified private route.

In a private report, include the affected version or commit, operating system, impact, minimal safe reproduction and any workaround. Use synthetic inputs. Remove credentials, personal identifiers, proprietary firmware and unrelated data. Coordinate disclosure with the maintainer.

## Maintainer procedure

The repository owner must enable and test private vulnerability reporting before inviting submissions. This policy alone does not enable it. Acknowledge reports privately, reproduce in an isolated environment, identify affected versions and prepare a fix and regression test. Coordinate a public description of the impact, affected versions and mitigation with the reporter.

Use the [ordinary issue process](CONTRIBUTING.md) for public-safe bugs such as unsupported peripherals or incorrect sample counts.
