// SPDX-License-Identifier: MIT
// What the walking view says (T-600, mockups 20 to 22): the reticle, the prompt
// under it and the line at the bottom center. The pawn holds them and the HUD
// draws them.

#pragma once

#include "CoreMinimal.h"

namespace ArchViz
{
	/** The ring at the center: solid when E would change something, hidden while T turns the sun. */
	enum class EReticle : uint8
	{
		Hidden,
		Open,
		Solid,
	};

	/** What E changes and its current value; empty when it changes nothing. */
	struct FPrompt
	{
		FString Label;
		FString Value;
		/** "1 of 2" beside Q when there is more than one thing to change. */
		FString Which;
	};

	/** The Esc menu's tabs that work (T-601). */
	enum class EMenuTab : uint8
	{
		Project,
		Light,
		Display,
		Controls,
	};

	/** The line at the bottom center; an error is drawn red. */
	struct FLine
	{
		FString Text;
		bool bError = false;
	};
}
