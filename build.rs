// Copyright (c) 2026 Munich Quantum Software Company GmbH
// All rights reserved.
//
// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

fn main() {
    println!("cargo::rerun-if-changed=pyproject.toml");
    let metadata: toml::Table = include_str!("pyproject.toml").parse().unwrap();
    let version = metadata["project"]["version"].as_str().unwrap();
    println!("cargo::rustc-env=MQT_CHECKS_VERSION={version}");
    let uv = metadata["tool"]["uv"]["required-version"]
        .as_str()
        .unwrap()
        .strip_prefix(">=")
        .unwrap();
    println!("cargo::rustc-env=MQT_UV_MINIMUM={uv}");
}
