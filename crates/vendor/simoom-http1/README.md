# simoom-http1 0.2.0

Source and tests from the crates.io release by Sudheesh PM at `fc1cd2c4e83848f72d137a6a35cb262e01bfa09e`, under Apache-2.0. Crabforge redirects the three parser imports through `scan`. Desktop targets keep upstream `simoom-sys` scanning. Android uses the equivalent scalar byte classes and scanner because `simoom-sys` 0.2.0 has no Android socket backend. The HTTP parser and decoder are shared across targets.
