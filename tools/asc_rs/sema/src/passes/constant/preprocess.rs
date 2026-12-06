// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (preprocess)
//!
//! Owner: WP G1.
//!
//! Helpers that live here: `PreprocessDefinitionTypeInfo` (all overloads), `checkDefaultValue`, `matchSignatures`, `checkInterfaceMethods`/`checkClassInterfaceMethods`/`checkInterfaceInterfaceMethods`, `compareTypeInfos`.
