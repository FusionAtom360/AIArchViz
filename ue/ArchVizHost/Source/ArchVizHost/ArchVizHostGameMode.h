// SPDX-License-Identifier: MIT

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "ArchVizHostGameMode.generated.h"

/**
 * Loads the Scene Package named by `-ArchVizPackage=<folder>`. With
 * `-ArchVizReport=<file>` it also writes what it loaded, in UE centimeters,
 * and exits. The load's Proposed items are listed on screen.
 */
UCLASS()
class AArchVizHostGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	AArchVizHostGameMode();

protected:
	virtual void BeginPlay() override;
};
