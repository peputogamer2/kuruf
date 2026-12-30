// Copyright 2026 The Kuruf Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//
// Brand-specific stub expected by chrome/installer/setup/BUILD.gn:56 when
// branding_path_product = "kuruf" (it resolves ${branding_path_product}_
// behaviors.cc). Copied from Chromium's chromium_behaviors.cc (BSD-3-Clause)
// without functional changes: Kuruf does not implement installer brand
// behaviours (no Google Update / Omaha integration).

#include "chrome/installer/setup/brand_behaviors.h"

namespace installer {

void UpdateInstallStatus() {}

std::wstring GetDistributionData() {
  return std::wstring();
}

void DoPostUninstallOperations(const base::Version& version,
                               const base::FilePath& local_data_path,
                               const std::wstring& distribution_data) {}

}  // namespace installer
