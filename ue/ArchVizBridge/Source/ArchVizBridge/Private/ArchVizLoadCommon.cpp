// SPDX-License-Identifier: MIT

#include "ArchVizLoadCommon.h"

#include "Components/LightComponent.h"
#include "Components/PrimitiveComponent.h"
#include "Components/SceneComponent.h"
#include "GameFramework/Actor.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace ArchViz
{
	bool ReadSceneBytes(const TArray<uint8>& Bytes, FScene& Out, FString& Error)
	{
		FString Json;
		FFileHelper::BufferToString(Json, Bytes.GetData(), Bytes.Num());
		return ParseScene(Json, Out, Error) && ParseModelFields(Json, Out, Error);
	}

	bool ReadScene(const FString& PackageDir, FScene& Out, FString& Error)
	{
		const FString SceneFile = PackageDir / TEXT("scene.json");
		FString Json;
		if (!FFileHelper::LoadFileToString(Json, *SceneFile))
		{
			Error = FString::Printf(TEXT("cannot read %s"), *SceneFile);
			return false;
		}
		return ParseScene(Json, Out, Error) && ParseModelFields(Json, Out, Error);
	}

	namespace
	{
		/** Gives an actor without a root a movable one at `At`. */
		void EnsureRoot(AActor& Owner, const FVector& At = FVector::ZeroVector)
		{
			if (!Owner.GetRootComponent())
			{
				USceneComponent* Root = NewObject<USceneComponent>(&Owner);
				Root->SetMobility(EComponentMobility::Movable);
				Owner.SetRootComponent(Root);
				Root->RegisterComponent();
				Root->SetWorldLocation(At);
			}
		}
	}

	void Attach(AActor& Owner, USceneComponent& Component, const FVector& At)
	{
		EnsureRoot(Owner);
		Component.SetMobility(EComponentMobility::Movable);
		Component.SetupAttachment(Owner.GetRootComponent());
		Component.RegisterComponent();
		Component.SetWorldLocation(At);
		Owner.AddInstanceComponent(&Component);
	}

	void ApplyTilts(const FScene& Scene, FLoadResult& Out)
	{
		for (const FElement& Element : Scene.Elements)
		{
			if (!Element.Tilt.IsSet())
			{
				continue;
			}
			const FTilt& Tilt = Element.Tilt.GetValue();
			USceneComponent* const Parts[] = { Out.Elements.FindRef(Element.Id), Out.Solids.FindRef(Element.Id),
				Out.Lights.FindRef(Element.Id) };
			for (USceneComponent* Part : Parts)
			{
				if (Part)
				{
					Part->SetWorldLocationAndRotation(
						Tilt.About + Tilt.Turn.RotateVector(Part->GetComponentLocation() - Tilt.About),
						Tilt.Turn * Part->GetComponentQuat());
				}
			}
		}
	}

	AActor* SpawnElementActor(AActor& Owner, const FElement& Element)
	{
		EnsureRoot(Owner);
		AActor* Actor = Owner.GetWorld()->SpawnActor<AActor>();
		EnsureRoot(*Actor, Element.Translation);
		Actor->Tags.Add(FName(*Element.Id));
		// Made hidden beside the scene on screen, a part of it stays so (T-670).
		Actor->SetActorHiddenInGame(Owner.IsHidden());
		Actor->SetActorEnableCollision(Owner.GetActorEnableCollision());
		Actor->AttachToActor(&Owner, FAttachmentTransformRules::KeepWorldTransform);
		return Actor;
	}

	void ShowScene(AActor& Owner)
	{
		TArray<AActor*> Actors;
		Owner.GetAttachedActors(Actors);
		Actors.Add(&Owner);
		for (AActor* Actor : Actors)
		{
			Actor->SetActorHiddenInGame(false);
			if (Actor->GetActorEnableCollision())
			{
				continue;
			}
			Actor->SetActorEnableCollision(true);
			// A component registered without collision has no body yet.
			Actor->ForEachComponent<UPrimitiveComponent>(
				false, [](UPrimitiveComponent* Component) { Component->RecreatePhysicsState(); });
		}
	}

	void DestroyScene(AActor& Owner)
	{
		TArray<AActor*> Elements;
		Owner.GetAttachedActors(Elements);
		for (AActor* Element : Elements)
		{
			Element->Destroy();
		}
		Owner.Destroy();
	}

	void PlaceFiducials(AActor& Owner, const FScene& Scene, FLoadResult& Out)
	{
		for (const FFiducial& Fiducial : Scene.Fiducials)
		{
			USceneComponent* Component = NewObject<USceneComponent>(&Owner);
			Attach(Owner, *Component, Fiducial.Position);
			Out.Fiducials.Add(Fiducial.Name, Component);
		}
	}
}
