Work from the affected package. Read its local instructions and only the documentation needed for the change. Run package tests there. Expand checks to consumers when shared behavior or workspace configuration changes.

Applications never depend on one another. Shared crates never depend on applications. Keep application dependencies local. Preserve vendor notices and document patch changes in docs/third-party.md.
