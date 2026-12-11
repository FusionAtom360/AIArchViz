// SPDX-License-Identifier: MIT
// The on-screen text: the Proposed items (spec 12.4) and what the last key
// did (12.3).

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/HUD.h"

#include "ArchVizHud.generated.h"

/**
 * Draws the Proposed lines of its pawn's package at the top left, and the
 * pawn's status line at the bottom; nothing when there are none.
 */
UCLASS()
class ARCHVIZBRIDGE_API AArchVizHud : public AHUD
{
	GENERATED_BODY()

public:
	virtual void DrawHUD() override;

private:
	/** Text lines on a dark box with its top left corner at (X, Y). */
	void DrawLines(const TArray<FString>& Lines, float X, float Y, float Scale);
};
