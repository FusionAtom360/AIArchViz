// SPDX-License-Identifier: MIT
// The on-screen list of Proposed items (spec 12.4).

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/HUD.h"

#include "ArchVizHud.generated.h"

/** Draws a load's Proposed lines at the top left; nothing when there are none. */
UCLASS()
class ARCHVIZBRIDGE_API AArchVizHud : public AHUD
{
	GENERATED_BODY()

public:
	TArray<FString> Proposed;

	virtual void DrawHUD() override;
};
