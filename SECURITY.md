# Security

Report a vulnerability privately through GitHub. Open the **Security** tab of the repository, then select
**Report a vulnerability**. Do not open a public issue for a vulnerability.

sokkel-gpui is in its early days. A release is a tag (`vX.Y.Z`), and an app depends on a tag. We put each fix
on `main`, and the next tag has it. We do not put fixes into older tags. Dependabot monitors the
dependencies, and a check compares them with the RustSec advisories. CodeQL checks the code.
