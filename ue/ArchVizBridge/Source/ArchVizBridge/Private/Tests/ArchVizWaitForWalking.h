// SPDX-License-Identifier: MIT
// The probes of the running game start once the loading screen is gone (T-605):
// `ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World))` before theirs.

#pragma once

#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizPawn.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"

DEFINE_LATENT_AUTOMATION_COMMAND_ONE_PARAMETER(FArchVizWaitForWalking, TWeakObjectPtr<UWorld>, World);

inline bool FArchVizWaitForWalking::Update()
{
	const APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
	const AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
	// Without a player the probe says so itself.
	return !Pawn || !Pawn->Waiting();
}

#endif
