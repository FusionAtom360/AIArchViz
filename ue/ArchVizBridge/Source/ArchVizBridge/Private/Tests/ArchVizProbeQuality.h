// SPDX-License-Identifier: MIT
// Runs a probe at one of the menu's qualities (T-602):
// `-ArchVizQuality=<1 to 4>`, 1 being Medium. Without it nothing is changed.

#pragma once

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizDisplay.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

namespace ArchViz::Tests
{
	/** The quality for as long as this lives; then the one there was. */
	struct FProbeQuality
	{
		int32 Before = 0;

		void Start()
		{
			int32 Level = 0;
			if (FParse::Value(FCommandLine::Get(), TEXT("ArchVizQuality="), Level))
			{
				Before = ArchViz::Quality();
				ArchViz::SetQuality(Level);
				UE_LOG(LogTemp, Display, TEXT("probe at quality %d"), ArchViz::Quality());
			}
		}

		~FProbeQuality()
		{
			if (Before > 0)
			{
				ArchViz::SetQuality(Before);
			}
		}
	};
}

#endif
