// SPDX-License-Identifier: MIT
// SHA-256 as manifest.sha256 writes it (T-642), by Windows' own CNG.

#include "ArchVizAssets.h"

#include "Windows/AllowWindowsPlatformTypes.h"
#include <bcrypt.h>
#include "Windows/HideWindowsPlatformTypes.h"

namespace ArchViz
{
	FString Sha256Hex(const TArray<uint8>& Bytes)
	{
		uint8 Hash[32] = {};
		// The provider's pseudo-handle: nothing to open or close.
		const NTSTATUS Status = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0,
			const_cast<PUCHAR>(Bytes.GetData()), static_cast<ULONG>(Bytes.Num()), Hash, sizeof(Hash));
		// An empty string matches no line, so a failure refuses the package.
		return Status >= 0 ? BytesToHex(Hash, sizeof(Hash)).ToLower() : FString();
	}
}
