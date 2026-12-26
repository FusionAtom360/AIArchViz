// SPDX-License-Identifier: MIT
// A model file for the tests (T-517).

#pragma once

#if WITH_DEV_AUTOMATION_TESTS

#include "CoreMinimal.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizModelTests.cpp.
	// `Finish` is more of the material's members, each ending in a comma (T-630).
	TArray<uint8> QuadGlb(float Width, float Height, const TCHAR* Skin = nullptr, const TCHAR* Name = TEXT(""),
		const TCHAR* Finish = TEXT(""));
}

#endif
