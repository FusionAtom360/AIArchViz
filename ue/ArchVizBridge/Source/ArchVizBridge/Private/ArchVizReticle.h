// SPDX-License-Identifier: MIT
// The reticle's two pictures (mockups 20 and 21), computed for the window's
// size so the small circles stay smooth.

#pragma once

#include "CoreMinimal.h"

class UTexture2D;

namespace ArchViz
{
	/** The open white ring, or with `bSolid` the blue dot E shows. */
	UTexture2D* MakeReticle(bool bSolid, float Scale);
}
