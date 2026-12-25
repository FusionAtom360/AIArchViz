// SPDX-License-Identifier: MIT
// Where the viewer's sun stands (T-565, spec 12.4). A setting of the viewer
// alone: the document, the Scene Package and selections.json know no sun.

#pragma once

#include "CoreMinimal.h"

namespace ArchViz
{
	/** How the sun is set (T-603): the menu and a tap of T show the same. */
	enum class ESunMode : uint8
	{
		Direction,
		Clock,
	};

	/** Degrees. The default is the T-405b sun. */
	struct FSun
	{
		/** Clockwise from plan +Y, the top of the plan: 0 to under 360. */
		double Bearing = 313.731944;
		/** Above the horizon: -18, which is night, to 90. */
		double Elevation = 16.285559;
	};
}
